package terminal

import (
	"context"
	"encoding/binary"
	"log/slog"
	"os"
	"slices"
	"strconv"
	"sync"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// MaxSessions bounds the terminals open at once.
const MaxSessions = 50

// StreamName is the Wails stream that carries the terminals.
const StreamName = "terminal"

// Conn is a frontend connection to the terminal stream
// (application.StreamConn).
type Conn interface {
	Receive() ([]byte, error)
	Send([]byte) error
	Close() error
}

// Manager starts the terminal sessions and keeps them until they are
// closed or the application ends.
type Manager struct {
	detector *Detector
	clock    core.Clock
	logger   *slog.Logger
	// custom returns the custom shell of the settings.
	custom func() CustomShell
	// start starts a pseudo terminal (process.StartPTY).
	start func(process.PTYCmd) (ptyProcess, error)
	home  func() (string, error)
	// opener opens the paths clicked in a terminal.
	opener opener

	// limits returns the most sessions open at once and the output kept
	// per session (settings); nil uses MaxSessions and DefaultScrollback.
	limits func() (sessions, scrollback int)
	// defaultShell returns the shell chosen in the settings ("" : detected).
	defaultShell func() string
	onExit       func(*Session, int)

	mu       sync.Mutex
	shells   []Shell
	sessions map[core.ID]*Session
}

// OnExit sets a function called when a shell ends, with its exit code.
func (m *Manager) OnExit(f func(*Session, int)) { m.onExit = f }

// SetLimits sets where the session limits come from.
func (m *Manager) SetLimits(limits func() (sessions, scrollback int)) { m.limits = limits }

// SetDefaultShell sets where the chosen default shell comes from.
func (m *Manager) SetDefaultShell(f func() string) { m.defaultShell = f }

func (m *Manager) currentLimits() (int, int) {
	if m.limits == nil {
		return MaxSessions, DefaultScrollback
	}
	sessions, scrollback := m.limits()
	if sessions <= 0 {
		sessions = MaxSessions
	}
	if scrollback <= 0 {
		scrollback = DefaultScrollback
	}
	return sessions, scrollback
}

// NewManager returns a manager of terminal sessions.
func NewManager(detector *Detector, clock core.Clock, logger *slog.Logger, custom func() CustomShell) *Manager {
	return &Manager{
		detector: detector, clock: clock, logger: core.ModuleLogger(logger, "terminal"), custom: custom,
		start: func(c process.PTYCmd) (ptyProcess, error) { return process.StartPTY(c) },
		home:  os.UserHomeDir,
		opener: opener{
			launch: detector.runner.Launch,
			reveal: platform.Reveal,
		},
		sessions: map[core.ID]*Session{},
	}
}

// Shells detects the shells again and returns them.
func (m *Manager) Shells(ctx context.Context) []Shell {
	shells := m.detector.Detect(ctx, m.custom())
	// The shell chosen in the settings is the default one when usable.
	if m.defaultShell != nil {
		if chosen := m.defaultShell(); chosen != "" && slices.ContainsFunc(shells, func(s Shell) bool { return s.ID == chosen && s.ErrorCode == "" }) {
			for i := range shells {
				shells[i].Default = shells[i].ID == chosen
			}
		}
	}
	m.mu.Lock()
	m.shells = shells
	m.mu.Unlock()
	return slices.Clone(shells)
}

func (m *Manager) shell(ctx context.Context, id string) (Shell, error) {
	m.mu.Lock()
	known := m.shells != nil
	m.mu.Unlock()
	if !known {
		m.Shells(ctx)
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, s := range m.shells {
		if s.ID != id {
			continue
		}
		if s.ErrorCode != "" {
			return Shell{}, core.E(s.ErrorCode, nil, "path", s.Path)
		}
		return s, nil
	}
	return Shell{}, core.E(core.CodeNotFound, nil, "shell", id)
}

// Start opens a terminal running the detected shell id in dir, or in the
// home folder of the user when dir is empty.
func (m *Manager) Start(ctx context.Context, shellID, dir string, cols, rows int) (*Session, error) {
	return m.Open(ctx, Options{ShellID: shellID, Dir: dir, Cols: cols, Rows: rows})
}

// Options describe a terminal to open.
type Options struct {
	ShellID    string
	Dir        string
	Cols, Rows int
	// Args are added after the arguments of the shell (profile).
	Args []string
	// Env adds variables to the environment (profile, not secrets).
	Env       map[string]string
	Title     string
	ProjectID string
	ProfileID string
	CommandID string
	// Startup is written to the shell once started, as if typed (a startup
	// command the user approved).
	Startup string
	// Command is run by the shell instead of an interactive session when
	// the shell supports it (RunMode); the terminal ends with its exit code.
	Command string
}

// RunMode tells how a shell runs a command given as an argument: the exit
// code of the terminal is then the one of the command. Other shells get the
// command typed in their interactive session (no exit code).
func RunMode(kind ShellKind) (func(command string) []string, bool) {
	switch kind {
	case ShellPwsh, ShellPowerShell:
		return func(c string) []string { return []string{"-NoLogo", "-Command", c} }, true
	case ShellGitBash:
		return func(c string) []string { return []string{"--login", "-c", c} }, true
	default:
		return nil, false
	}
}

// Open opens a terminal. Only detected shells (and the custom shell of the
// settings) can be started; commands run only when the user approved them
// (checked by the caller).
func (m *Manager) Open(ctx context.Context, o Options) (*Session, error) {
	shellID, dir, cols, rows := o.ShellID, o.Dir, o.Cols, o.Rows
	shell, err := m.shell(ctx, shellID)
	if err != nil {
		return nil, err
	}
	if dir == "" {
		if dir, err = m.home(); err != nil {
			return nil, core.E(core.CodePathNotFound, err)
		}
	}
	dir, err = pathguard.Clean(dir)
	if err != nil {
		return nil, err
	}
	if info, err := os.Stat(dir); err != nil || !info.IsDir() {
		return nil, core.E(core.CodePathNotFound, err, "path", dir)
	}
	limit, scrollback := m.currentLimits()
	m.mu.Lock()
	open := len(m.sessions)
	m.mu.Unlock()
	if open >= limit {
		return nil, core.E(core.CodeTerminalLimitReached, nil, "limit", strconv.Itoa(limit))
	}
	args := slices.Clone(shell.Args)
	if shell.Kind == ShellWSL {
		args = append(args, "--cd", dir)
	}
	typed := o.Startup
	runs := false
	if o.Command != "" {
		if run, ok := RunMode(shell.Kind); ok {
			args, runs = run(o.Command), true
		} else {
			typed = o.Command
		}
	} else {
		args = append(args, o.Args...)
	}
	env := map[string]string{}
	for k, v := range o.Env {
		env[k] = v
	}
	env["TERM"], env["COLORTERM"] = "xterm-256color", "truecolor"
	pty, err := m.start(process.PTYCmd{Program: shell.Path, Args: args, Dir: dir, Cols: cols, Rows: rows, Env: env})
	if err != nil {
		return nil, err
	}
	s := newSessionWith(core.NewID(), shell, dir, m.clock.Now(), pty, m.logger, scrollback)
	s.ProjectID, s.ProfileID, s.CommandID, s.title, s.RunsCommand = o.ProjectID, o.ProfileID, o.CommandID, o.Title, runs
	s.mu.Lock()
	s.onExit = m.onExit
	s.mu.Unlock()
	if typed != "" {
		if err := s.Write([]byte(typed + "\r")); err != nil {
			m.logger.Debug("startup command not written", slog.Any("error", err))
		}
	}
	m.mu.Lock()
	m.sessions[s.ID] = s
	m.mu.Unlock()
	m.logger.Info("terminal started", slog.String("session", s.ID.String()), slog.String("shell", string(shell.Kind)))
	return s, nil
}

// Get returns an open session.
func (m *Manager) Get(id core.ID) (*Session, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if s, ok := m.sessions[id]; ok {
		return s, nil
	}
	return nil, core.E(core.CodeNotFound, nil, "session", id.String())
}

// List returns the open sessions, oldest first.
func (m *Manager) List() []*Session {
	m.mu.Lock()
	defer m.mu.Unlock()
	list := make([]*Session, 0, len(m.sessions))
	for _, s := range m.sessions {
		list = append(list, s)
	}
	slices.SortFunc(list, func(a, b *Session) int { return a.CreatedAt.Compare(b.CreatedAt) })
	return list
}

// Close kills a session and forgets it.
func (m *Manager) Close(id core.ID) error {
	m.mu.Lock()
	s, ok := m.sessions[id]
	delete(m.sessions, id)
	m.mu.Unlock()
	if !ok {
		return core.E(core.CodeNotFound, nil, "session", id.String())
	}
	s.Close()
	return nil
}

// CloseAll kills every session; it is called when the application ends.
func (m *Manager) CloseAll() {
	m.mu.Lock()
	sessions := m.sessions
	m.sessions = map[core.ID]*Session{}
	m.mu.Unlock()
	var wg sync.WaitGroup
	for _, s := range sessions {
		wg.Go(s.Close)
	}
	wg.Wait()
}

// Serve runs one frontend connection: the first frame names the session,
// then input and acknowledgements arrive while output is sent.
func (m *Manager) Serve(conn Conn) {
	defer conn.Close() //nolint:errcheck // nothing to do on failure
	first, err := conn.Receive()
	if err != nil {
		return
	}
	var s *Session
	if len(first) > 1 && (first[0] == FrameOpen || first[0] == FrameOpenReplay) {
		if id, err := core.ParseID(string(first[1:])); err == nil {
			s, _ = m.Get(id)
		}
	}
	if s == nil {
		_ = conn.Send([]byte{FrameGone})
		return
	}
	if exit := s.attach(conn, first[0] == FrameOpenReplay); exit != nil {
		_ = conn.Send(exit)
	}
	defer s.detach(conn)
	for {
		frame, err := conn.Receive()
		if err != nil {
			return
		}
		if len(frame) == 0 {
			continue
		}
		switch frame[0] {
		case FrameInput:
			if err := s.Write(frame[1:]); err != nil {
				m.logger.Debug("terminal input lost", slog.String("session", s.ID.String()), slog.Any("error", err))
			}
		case FrameAck:
			if len(frame) == 5 {
				s.ack(int(binary.LittleEndian.Uint32(frame[1:])))
			}
		}
	}
}

// Busy counts the sessions running a program besides their shell.
func (m *Manager) Busy() int {
	n := 0
	for _, s := range m.List() {
		if busy, _ := s.Activity(); busy {
			n++
		}
	}
	return n
}
