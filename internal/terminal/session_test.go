package terminal

import (
	"bytes"
	"context"
	"encoding/binary"
	"errors"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// fakePTY is a pseudo terminal driven by the test.
type fakePTY struct {
	out  *io.PipeReader
	feed *io.PipeWriter

	mu     sync.Mutex
	input  bytes.Buffer
	sizes  [][2]int
	code   int
	done   chan struct{}
	ended  sync.Once
	closed bool
}

func newFakePTY() *fakePTY {
	r, w := io.Pipe()
	return &fakePTY{out: r, feed: w, done: make(chan struct{})}
}

func (p *fakePTY) Read(b []byte) (int, error) { return p.out.Read(b) }

func (p *fakePTY) Write(b []byte) (int, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.input.Write(b)
}

func (p *fakePTY) Resize(cols, rows int) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.sizes = append(p.sizes, [2]int{cols, rows})
	return nil
}

func (p *fakePTY) Done() <-chan struct{} { return p.done }

func (p *fakePTY) ExitCode() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.code
}

// print makes the shell print s.
func (p *fakePTY) print(s string) { _, _ = p.feed.Write([]byte(s)) }

// exit ends the shell with code.
func (p *fakePTY) exit(code int) {
	p.ended.Do(func() {
		p.mu.Lock()
		p.code = code
		p.mu.Unlock()
		_ = p.feed.Close()
		close(p.done)
	})
}

func (p *fakePTY) Close() error {
	p.mu.Lock()
	p.closed = true
	p.mu.Unlock()
	p.exit(1)
	return nil
}

func (p *fakePTY) inputString() string {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.input.String()
}

// fakeConn is a frontend connection.
type fakeConn struct {
	in chan []byte

	mu     sync.Mutex
	frames [][]byte
	fail   bool
	closed bool
	sent   chan struct{}
}

func newFakeConn() *fakeConn {
	return &fakeConn{in: make(chan []byte, 16), sent: make(chan struct{}, 1024)}
}

func (c *fakeConn) Receive() ([]byte, error) {
	f, ok := <-c.in
	if !ok {
		return nil, errors.New("closed")
	}
	return f, nil
}

func (c *fakeConn) Send(f []byte) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.fail || c.closed {
		return errors.New("closed")
	}
	c.frames = append(c.frames, bytes.Clone(f))
	c.sent <- struct{}{}
	return nil
}

func (c *fakeConn) Close() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.closed {
		c.closed = true
	}
	return nil
}

// output returns the data frames received, joined, and the exit code
// (-1 without exit frame).
func (c *fakeConn) output() (string, int) {
	c.mu.Lock()
	defer c.mu.Unlock()
	var b strings.Builder
	code := -1
	for _, f := range c.frames {
		switch f[0] {
		case FrameData:
			b.Write(f[1:])
		case FrameExit:
			code = int(int32(binary.LittleEndian.Uint32(f[1:]))) //nolint:gosec // test
		}
	}
	return b.String(), code
}

func waitUntil(t *testing.T, what string, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for !cond() {
		if time.Now().After(deadline) {
			t.Fatalf("timeout: %s", what)
		}
		time.Sleep(5 * time.Millisecond)
	}
}

func testSession(t *testing.T) (*Session, *fakePTY) {
	t.Helper()
	pty := newFakePTY()
	s := newSession(core.NewID(), Shell{ID: "cmd", Kind: ShellCmd}, `C:\Users\me`, time.Now(), pty, slog.New(slog.DiscardHandler))
	t.Cleanup(s.Close)
	return s, pty
}

func TestSessionDeliversOutputThenExit(t *testing.T) {
	s, pty := testSession(t)
	conn := newFakeConn()
	s.attach(conn)
	pty.print("héllo ")
	pty.print("wörld")
	pty.exit(3)
	waitUntil(t, "exit frame", func() bool { _, code := conn.output(); return code == 3 })
	if out, _ := conn.output(); out != "héllo wörld" {
		t.Errorf("output %q", out)
	}
	if !s.Exited() || s.ExitCode() != 3 {
		t.Errorf("exited %v, code %d", s.Exited(), s.ExitCode())
	}
	// A connection attached after the end receives the exit code again.
	late := newFakeConn()
	if exit := s.attach(late); exit == nil || exit[0] != FrameExit {
		t.Errorf("exit frame not replayed: %v", exit)
	}
}

func TestSessionWaitsForAConnection(t *testing.T) {
	s, pty := testSession(t)
	pty.print("before")
	time.Sleep(20 * time.Millisecond)
	conn := newFakeConn()
	s.attach(conn)
	waitUntil(t, "output", func() bool { out, _ := conn.output(); return out == "before" })
}

func TestSessionResendsAfterAFailedSend(t *testing.T) {
	s, pty := testSession(t)
	broken := newFakeConn()
	broken.fail = true
	s.attach(broken)
	pty.print("kept")
	time.Sleep(20 * time.Millisecond)
	conn := newFakeConn()
	s.attach(conn)
	waitUntil(t, "output", func() bool { out, _ := conn.output(); return out == "kept" })
}

func TestSessionFlowControl(t *testing.T) {
	s, pty := testSession(t)
	conn := newFakeConn()
	s.attach(conn)
	chunk := strings.Repeat("x", readChunk)
	go func() {
		for range 3 * maxUnacked / readChunk {
			pty.print(chunk)
		}
	}()
	// Output stops once maxUnacked bytes wait for an acknowledgement.
	waitUntil(t, "first output", func() bool { out, _ := conn.output(); return len(out) >= maxUnacked })
	time.Sleep(50 * time.Millisecond)
	out, _ := conn.output()
	if len(out) > maxUnacked+batchMax+readChunk {
		t.Fatalf("%d bytes sent without acknowledgement", len(out))
	}
	s.ack(len(out))
	waitUntil(t, "more output", func() bool { more, _ := conn.output(); return len(more) > len(out) })
}

func TestSessionGroupsHeavyOutput(t *testing.T) {
	s, pty := testSession(t)
	conn := newFakeConn()
	s.attach(conn)
	chunk := strings.Repeat("y", readChunk)
	for range 4 {
		pty.print(chunk)
	}
	waitUntil(t, "output", func() bool { out, _ := conn.output(); return len(out) == 4*readChunk })
	conn.mu.Lock()
	frames := len(conn.frames)
	conn.mu.Unlock()
	if frames > 3 {
		t.Errorf("%d frames for %d chunks: output not grouped", frames, 4)
	}
}

// ConPTY writes a line at a time: a stream of short lines must still be
// grouped, while a key echoed after a pause leaves at once.
func TestSessionGroupsStreamingLines(t *testing.T) {
	s, pty := testSession(t)
	conn := newFakeConn()
	s.attach(conn)
	line := strings.Repeat("l", 98) + "\r\n"
	const lines = 2000
	go func() {
		for range lines {
			pty.print(line)
		}
	}()
	waitUntil(t, "output", func() bool { out, _ := conn.output(); return len(out) == lines*len(line) })
	conn.mu.Lock()
	frames := len(conn.frames)
	conn.mu.Unlock()
	if frames > lines/10 {
		t.Errorf("%d frames for %d lines: streaming output not grouped", frames, lines)
	}

	time.Sleep(3 * streamWindow)
	start := time.Now()
	pty.print("x")
	waitUntil(t, "echo", func() bool { out, _ := conn.output(); return strings.HasSuffix(out, "x") })
	if d := time.Since(start); d >= batchDelay*3 {
		t.Errorf("echo after a pause took %v", d)
	}
}

func TestSessionInputAndResize(t *testing.T) {
	s, pty := testSession(t)
	if err := s.Write([]byte("dir\r")); err != nil {
		t.Fatal(err)
	}
	if err := s.Resize(100, 40); err != nil {
		t.Fatal(err)
	}
	if pty.inputString() != "dir\r" || len(pty.sizes) != 1 {
		t.Errorf("input %q, sizes %v", pty.inputString(), pty.sizes)
	}
	pty.exit(0)
	conn := newFakeConn()
	s.attach(conn)
	waitUntil(t, "exit", s.Exited)
	_ = s.Write([]byte("ignored"))
	if pty.inputString() != "dir\r" {
		t.Errorf("input written after the end: %q", pty.inputString())
	}
}

func TestSessionCloseKillsTheShell(t *testing.T) {
	s, pty := testSession(t)
	done := make(chan struct{})
	go func() {
		s.Close()
		close(done)
	}()
	select {
	case <-done:
	case <-time.After(10 * time.Second):
		t.Fatal("Close blocked without a connection")
	}
	if !pty.closed {
		t.Error("pseudo terminal not closed")
	}
}

// testManager returns a manager whose shells are fixed and whose pseudo
// terminals are fakes.
func testManager(t *testing.T, shells ...Shell) (*Manager, *[]process.PTYCmd, *[]*fakePTY) {
	t.Helper()
	var cmds []process.PTYCmd
	var ptys []*fakePTY
	m := NewManager(&Detector{}, core.NewFakeClock(time.Unix(1, 0)), nil, func() CustomShell { return CustomShell{} })
	m.shells = shells
	homeDir := t.TempDir()
	m.home = func() (string, error) { return homeDir, nil }
	m.start = func(c process.PTYCmd) (ptyProcess, error) {
		cmds = append(cmds, c)
		p := newFakePTY()
		ptys = append(ptys, p)
		return p, nil
	}
	t.Cleanup(m.CloseAll)
	return m, &cmds, &ptys
}

func TestManagerStart(t *testing.T) {
	m, cmds, _ := testManager(t,
		Shell{ID: "pwsh", Kind: ShellPwsh, Path: `C:\pwsh.exe`, Args: []string{"-NoLogo"}},
		Shell{ID: "wsl:Ubuntu", Kind: ShellWSL, Path: `C:\Windows\System32\wsl.exe`, Args: []string{"-d", "Ubuntu"}},
		Shell{ID: "custom", Kind: ShellCustom, Path: "x", ErrorCode: core.CodePathNotFound},
	)
	ctx := context.Background()
	s, err := m.Start(ctx, "pwsh", "", 120, 30)
	if err != nil {
		t.Fatal(err)
	}
	c := (*cmds)[0]
	if c.Program != `C:\pwsh.exe` || strings.Join(c.Args, " ") != "-NoLogo" || c.Dir != m.mustHome(t) ||
		c.Cols != 120 || c.Rows != 30 || c.Env["TERM"] != "xterm-256color" || c.Env["COLORTERM"] != "truecolor" {
		t.Errorf("command %+v", c)
	}
	if got, _ := m.Get(s.ID); got != s || len(m.List()) != 1 {
		t.Error("session not registered")
	}
	if _, err := m.Start(ctx, "wsl:Ubuntu", "", 80, 24); err != nil {
		t.Fatal(err)
	}
	if got := strings.Join((*cmds)[1].Args, " "); got != "-d Ubuntu --cd "+m.mustHome(t) {
		t.Errorf("WSL arguments %q", got)
	}
	project := t.TempDir()
	if _, err := m.Start(ctx, "pwsh", project, 80, 24); err != nil || (*cmds)[2].Dir != project {
		t.Errorf("start in a project: %v, dir %q", err, (*cmds)[len(*cmds)-1].Dir)
	}
	if _, err := m.Start(ctx, "pwsh", filepath.Join(project, "missing"), 80, 24); core.CodeOf(err) != core.CodePathNotFound {
		t.Errorf("missing folder: %v", err)
	}
	if _, err := m.Start(ctx, "pwsh", "relative", 80, 24); core.CodeOf(err) == "" {
		t.Error("relative folder accepted")
	}
	if _, err := m.Start(ctx, "bash", "", 80, 24); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown shell: %v", err)
	}
	if _, err := m.Start(ctx, "custom", "", 80, 24); core.CodeOf(err) != core.CodePathNotFound {
		t.Errorf("invalid custom shell: %v", err)
	}
	if err := m.Close(s.ID); err != nil {
		t.Fatal(err)
	}
	if _, err := m.Get(s.ID); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("closed session still there: %v", err)
	}
}

func TestManagerLimit(t *testing.T) {
	m, _, _ := testManager(t, Shell{ID: "cmd", Kind: ShellCmd, Path: `C:\cmd.exe`})
	for range MaxSessions {
		if _, err := m.Start(context.Background(), "cmd", "", 80, 24); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := m.Start(context.Background(), "cmd", "", 80, 24); core.CodeOf(err) != core.CodeTerminalLimitReached {
		t.Errorf("got %v", err)
	}
}

func TestServe(t *testing.T) {
	m, _, ptys := testManager(t, Shell{ID: "cmd", Kind: ShellCmd, Path: `C:\cmd.exe`})
	s, err := m.Start(context.Background(), "cmd", "", 80, 24)
	if err != nil {
		t.Fatal(err)
	}
	pty := (*ptys)[0]
	conn := newFakeConn()
	served := make(chan struct{})
	go func() {
		m.Serve(conn)
		close(served)
	}()
	conn.in <- append([]byte{FrameOpen}, s.ID...)
	conn.in <- append([]byte{FrameInput}, "echo hi\r"...)
	conn.in <- binary.LittleEndian.AppendUint32([]byte{FrameAck}, 10)
	conn.in <- []byte{}
	waitUntil(t, "input", func() bool { return pty.inputString() == "echo hi\r" })
	pty.print("hi\r\n")
	pty.exit(0)
	waitUntil(t, "exit", func() bool { _, code := conn.output(); return code == 0 })
	close(conn.in)
	<-served

	// Unknown session, bad first frame.
	for _, first := range [][]byte{append([]byte{FrameOpen}, "nope"...), {FrameInput, 'x'}} {
		c := newFakeConn()
		c.in <- first
		m.Serve(c)
		if len(c.frames) != 1 || c.frames[0][0] != FrameGone || !c.closed {
			t.Errorf("first frame %q: frames %q", first, c.frames)
		}
	}
}

func (m *Manager) mustHome(t *testing.T) string {
	t.Helper()
	h, err := m.home()
	if err != nil {
		t.Fatal(err)
	}
	return h
}

func TestOpenPath(t *testing.T) {
	m, _, _ := testManager(t, Shell{ID: "cmd", Kind: ShellCmd, Path: `C:\cmd.exe`})
	ctx := context.Background()
	s, err := m.Start(ctx, "cmd", "", 80, 24)
	if err != nil {
		t.Fatal(err)
	}
	dir := m.mustHome(t)
	file := filepath.Join(dir, "src", "main.go")
	if err := os.MkdirAll(filepath.Dir(file), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(file, []byte("package main"), 0o600); err != nil {
		t.Fatal(err)
	}
	editor := filepath.Join(t.TempDir(), "Code.exe")
	var launched []process.LaunchCmd
	var revealed []string
	m.opener = opener{
		getenv: func(string) string { return "" },
		isFile: func(p string) bool { return p == editor },
		launch: func(c process.LaunchCmd) error { launched = append(launched, c); return nil },
		reveal: func(p string) error { revealed = append(revealed, p); return nil },
	}

	// Without an editor, files and folders are shown in the explorer.
	if err := m.OpenPath(ctx, s.ID, "src/main.go", 3, 1); err != nil {
		t.Fatal(err)
	}
	if err := m.OpenPath(ctx, s.ID, dir, 0, 0); err != nil {
		t.Fatal(err)
	}
	if len(revealed) != 2 || revealed[0] != file || revealed[1] != dir || len(launched) != 0 {
		t.Errorf("revealed %v, launched %v", revealed, launched)
	}

	// With Visual Studio Code, a file opens at its line.
	if isWindows {
		m.opener.getenv = func(k string) string {
			if k == "LOCALAPPDATA" {
				return filepath.Dir(filepath.Dir(filepath.Dir(editor)))
			}
			return ""
		}
		m.opener.isFile = func(p string) bool {
			return strings.EqualFold(filepath.Base(p), "Code.exe") && strings.Contains(p, "Microsoft VS Code")
		}
		if err := m.OpenPath(ctx, s.ID, file, 12, 5); err != nil {
			t.Fatal(err)
		}
		if len(launched) != 1 || strings.Join(launched[0].Args, " ") != "--goto "+file+":12:5" ||
			!strings.HasSuffix(launched[0].Program, `Microsoft VS Code\Code.exe`) {
			t.Errorf("launched %+v", launched)
		}
	}

	for name, path := range map[string]string{
		"missing": filepath.Join(dir, "missing.txt"),
		"empty":   "",
		"nul":     "a\x00b",
	} {
		if err := m.OpenPath(ctx, s.ID, path, 0, 0); err == nil {
			t.Errorf("%s: accepted", name)
		}
	}
	if err := m.OpenPath(ctx, core.NewID(), file, 0, 0); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown session: %v", err)
	}
}
