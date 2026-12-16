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

	mu       sync.Mutex
	shells   []Shell
	sessions map[core.ID]*Session
}

// NewManager returns a manager of terminal sessions.
func NewManager(detector *Detector, clock core.Clock, logger *slog.Logger, custom func() CustomShell) *Manager {
	return &Manager{
		detector: detector, clock: clock, logger: core.ModuleLogger(logger, "terminal"), custom: custom,
		start: func(c process.PTYCmd) (ptyProcess, error) { return process.StartPTY(c) },
		home:  os.UserHomeDir,
		opener: opener{
			getenv: os.Getenv,
			isFile: isFile,
			launch: detector.runner.Launch,
			reveal: platform.Reveal,
		},
		sessions: map[core.ID]*Session{},
	}
}

// Shells detects the shells again and returns them.
func (m *Manager) Shells(ctx context.Context) []Shell {
	shells := m.detector.Detect(ctx, m.custom())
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
// user's home folder when dir is empty. Only detected shells (and the
// custom shell of the settings) can be started; nothing else is run.
func (m *Manager) Start(ctx context.Context, shellID, dir string, cols, rows int) (*Session, error) {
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
	m.mu.Lock()
	open := len(m.sessions)
	m.mu.Unlock()
	if open >= MaxSessions {
		return nil, core.E(core.CodeTerminalLimitReached, nil, "limit", strconv.Itoa(MaxSessions))
	}
	args := slices.Clone(shell.Args)
	if shell.Kind == ShellWSL {
		args = append(args, "--cd", dir)
	}
	pty, err := m.start(process.PTYCmd{
		Program: shell.Path, Args: args, Dir: dir, Cols: cols, Rows: rows,
		Env: map[string]string{"TERM": "xterm-256color", "COLORTERM": "truecolor"},
	})
	if err != nil {
		return nil, err
	}
	s := newSession(core.NewID(), shell, dir, m.clock.Now(), pty, m.logger)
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
	if len(first) > 1 && first[0] == FrameOpen {
		if id, err := core.ParseID(string(first[1:])); err == nil {
			s, _ = m.Get(id)
		}
	}
	if s == nil {
		_ = conn.Send([]byte{FrameGone})
		return
	}
	if exit := s.attach(conn); exit != nil {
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
