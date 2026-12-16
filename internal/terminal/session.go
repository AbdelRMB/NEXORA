package terminal

import (
	"encoding/binary"
	"io"
	"log/slog"
	"strings"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// Frames sent to the frontend start with a kind byte.
const (
	// FrameData is followed by terminal output (VT sequences, UTF-8; a
	// character may be split between two frames).
	FrameData byte = 'd'
	// FrameExit is followed by the exit code (int32, little endian).
	FrameExit byte = 'x'
	// FrameGone tells that the session does not exist (any more).
	FrameGone byte = 'g'
)

// Frames received from the frontend start with a kind byte.
const (
	// FrameOpen is followed by the session ID; it must be the first frame.
	FrameOpen byte = 'o'
	// FrameOpenReplay opens like FrameOpen and first receives the output
	// kept by the session (a new, empty view).
	FrameOpenReplay byte = 'r'
	// FrameInput is followed by keyboard input, written as is.
	FrameInput byte = 'i'
	// FrameAck is followed by the number of output bytes displayed (uint32,
	// little endian).
	FrameAck byte = 'a'
)

const (
	readChunk = 32 << 10
	// batchMax and batchDelay group streaming output into fewer, larger
	// frames: ConPTY writes a line at a time, and every frame has a fixed
	// cost (transport, parsing, acknowledgement). Output is streaming when
	// the previous frame left less than streamWindow ago, or when a read
	// filled its buffer. Interactive output (a key echoed after a pause) is
	// sent at once.
	batchMax     = 64 << 10
	batchDelay   = 8 * time.Millisecond
	streamWindow = 20 * time.Millisecond
	// maxUnacked bounds output sent to the frontend and not yet displayed.
	// Past it, reading the terminal pauses, and the program writing to it
	// waits: memory stays bounded whatever it prints.
	maxUnacked = 1 << 20
)

// ptyProcess is what a session needs from process.PTY (faked in tests).
type ptyProcess interface {
	io.ReadWriter
	Resize(cols, rows int) error
	Pid() int
	Done() <-chan struct{}
	ExitCode() int
	Close() error
}

// Output is a frontend connection that displays a session.
type Output interface {
	Send(frame []byte) error
}

// Session is a shell running in a pseudo terminal. It outlives the
// frontend connections that display it: after a reload, the page attaches
// again and output resumes.
type Session struct {
	ID        core.ID
	Shell     Shell
	Dir       string
	CreatedAt time.Time
	ProjectID string // "" when not opened from a project
	ProfileID string // "" without a profile
	CommandID string // the saved command it runs, if any
	// RunsCommand is true when the shell runs a command given as an
	// argument: its exit code is the one of the command.
	RunsCommand bool

	pty    ptyProcess
	logger *slog.Logger
	chunks chan []byte
	done   chan struct{}

	mu        sync.Mutex
	cond      *sync.Cond
	out       Output
	unacked   int
	closed    bool
	exited    bool
	exitCode  int
	exitFrame []byte // sent again to connections attached after the end
	title     string
	history   *ring // the last output, redrawn in a new view
	onExit    func(*Session, int)
}

func newSession(id core.ID, shell Shell, dir string, now time.Time, pty ptyProcess, logger *slog.Logger) *Session {
	return newSessionWith(id, shell, dir, now, pty, logger, DefaultScrollback)
}

// DefaultScrollback is the output kept per session to redraw it (2 MB).
const DefaultScrollback = 2 << 20

func newSessionWith(id core.ID, shell Shell, dir string, now time.Time, pty ptyProcess, logger *slog.Logger, scrollback int) *Session {
	s := &Session{
		ID: id, Shell: shell, Dir: dir, CreatedAt: now, history: newRing(scrollback),
		pty: pty, logger: logger,
		chunks: make(chan []byte, 8),
		done:   make(chan struct{}),
	}
	s.cond = sync.NewCond(&s.mu)
	go s.read()
	go s.pump()
	return s
}

// read copies the terminal output into chunks. It blocks when the pump is
// behind, which pauses the program.
func (s *Session) read() {
	defer close(s.chunks)
	for {
		b := make([]byte, readChunk)
		n, err := s.pty.Read(b)
		if n > 0 {
			s.chunks <- b[:n]
		}
		if err != nil {
			return
		}
	}
}

// pump groups the chunks into frames and delivers them, then the exit code.
func (s *Session) pump() {
	defer close(s.done)
	var lastSent time.Time
	for chunk := range s.chunks {
		frame := append(make([]byte, 0, batchMax+readChunk+1), FrameData)
		frame = append(frame, chunk...)
		streaming := len(chunk) == readChunk || time.Since(lastSent) < streamWindow
		frame = s.collect(frame, streaming)
		s.deliver(frame, len(frame)-1)
		lastSent = time.Now()
	}
	<-s.pty.Done()
	code := s.pty.ExitCode()
	exit := binary.LittleEndian.AppendUint32([]byte{FrameExit}, uint32(int32(code))) //nolint:gosec // sign kept on purpose
	s.mu.Lock()
	s.exited, s.exitCode = true, code
	s.mu.Unlock()
	s.logger.Info("terminal ended", slog.String("session", s.ID.String()), slog.Int("exitCode", code))
	s.mu.Lock()
	onExit := s.onExit
	s.mu.Unlock()
	if onExit != nil {
		onExit(s, code)
	}
	s.deliver(exit, 0)
	s.mu.Lock()
	s.exitFrame = exit
	s.mu.Unlock()
}

// collect adds the chunks already waiting to frame; when the output is
// streaming it also waits a little for the next ones.
func (s *Session) collect(frame []byte, streaming bool) []byte {
	var timeout <-chan time.Time
	if streaming {
		timer := time.NewTimer(batchDelay)
		defer timer.Stop()
		timeout = timer.C
	}
	for len(frame) <= batchMax {
		var chunk []byte
		var ok bool
		if timeout == nil {
			select {
			case chunk, ok = <-s.chunks:
			default:
				return frame
			}
		} else {
			select {
			case chunk, ok = <-s.chunks:
			case <-timeout:
				return frame
			}
		}
		if !ok {
			return frame
		}
		frame = append(frame, chunk...)
	}
	return frame
}

// deliver sends frame to the attached connection, waiting for one and for
// the frontend to catch up. A frame whose sending failed (page reloaded) is
// sent again to the next connection. size counts the output bytes, which
// the frontend acknowledges.
func (s *Session) deliver(frame []byte, size int) {
	for {
		s.mu.Lock()
		for !s.closed && (s.out == nil || s.unacked >= maxUnacked) {
			s.cond.Wait()
		}
		if s.closed {
			s.mu.Unlock()
			return
		}
		out := s.out
		s.unacked += size
		s.mu.Unlock()
		if err := out.Send(frame); err == nil {
			if size > 0 && frame[0] == FrameData {
				s.mu.Lock()
				s.history.write(frame[1:])
				s.mu.Unlock()
			}
			return
		}
		s.detach(out)
	}
}

// attach displays the session on out, which replaces any previous
// connection. With replay, the output kept is sent first, so that a new
// view shows what the terminal displayed; nothing is sent in between. It
// returns the exit frame when the session already ended.
func (s *Session) attach(out Output, replay bool) []byte {
	s.mu.Lock()
	// No frame goes out while the history is sent.
	s.out = nil
	var history []byte
	if replay {
		history = s.history.bytes()
	}
	s.mu.Unlock()
	sent := 0
	if len(history) > 0 && out.Send(append([]byte{FrameData}, history...)) == nil {
		sent = len(history)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.out, s.unacked = out, sent
	s.cond.Broadcast()
	return s.exitFrame
}

// Title is the name shown in the tab; empty uses the shell.
func (s *Session) Title() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.title
}

// SetTitle renames the session.
func (s *Session) SetTitle(title string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.title = title
}

// Activity tells whether a program runs in the shell, and the name of the
// most recently started one (approximation of the foreground program).
func (s *Session) Activity() (busy bool, program string) {
	if s.Exited() {
		return false, ""
	}
	list, err := descendants(s.pty.Pid())
	if err != nil || len(list) == 0 {
		return false, ""
	}
	last := list[len(list)-1]
	return true, strings.TrimSuffix(strings.TrimSuffix(last.Name, ".exe"), ".EXE")
}

// descendants lists the programs started from a process (replaced in tests).
var descendants = process.Descendants

func (s *Session) detach(out Output) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.out == out {
		s.out, s.unacked = nil, 0
	}
}

// ack records output displayed by the frontend.
func (s *Session) ack(n int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.unacked = max(0, s.unacked-n)
	s.cond.Broadcast()
}

// Write sends keyboard input to the shell. Input after the end is dropped.
func (s *Session) Write(data []byte) error {
	if s.Exited() {
		return nil
	}
	if _, err := s.pty.Write(data); err != nil {
		return core.E(core.CodeProcessFailed, err)
	}
	return nil
}

// Resize changes the size of the terminal.
func (s *Session) Resize(cols, rows int) error {
	if s.Exited() {
		return nil
	}
	return s.pty.Resize(cols, rows)
}

// Exited reports whether the shell has ended.
func (s *Session) Exited() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.exited
}

// ExitCode returns the exit code of the shell once it has ended.
func (s *Session) ExitCode() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.exitCode
}

// closeTimeout bounds the wait for the end of a session being closed.
const closeTimeout = 5 * time.Second

// Close kills the shell and all the programs it started.
func (s *Session) Close() {
	s.mu.Lock()
	s.closed = true
	s.cond.Broadcast()
	s.mu.Unlock()
	_ = s.pty.Close()
	select {
	case <-s.done:
	case <-time.After(closeTimeout):
		s.logger.Warn("terminal did not stop in time", slog.String("session", s.ID.String()))
	}
}
