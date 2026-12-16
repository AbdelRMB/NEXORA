//go:build windows

package process

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"time"
	"unicode/utf16"
	"unsafe"

	"golang.org/x/sys/windows"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// PTY is a program running in a Windows pseudo console (ConPTY). The program
// and all its descendants live in a Job Object: closing the PTY, or NEXORA
// ending in any way, kills them.
type PTY struct {
	in, out *os.File
	console windows.Handle
	process windows.Handle
	job     windows.Handle
	pid     int

	// consoleMu guards console, which is freed by ClosePseudoConsole: no
	// call may use it afterwards.
	consoleMu     sync.Mutex
	consoleClosed bool
	closeOnce     sync.Once
	done          chan struct{}
	mu            sync.Mutex
	exitCode      int
}

// StartPTY starts c.Program in a new pseudo console.
func StartPTY(c PTYCmd) (*PTY, error) {
	if err := c.validate(); err != nil {
		return nil, err
	}
	if !platform.CurrentOS().SupportsConPTY() {
		return nil, core.E(core.CodeUnsupportedPlatform, nil)
	}
	var inRead, inWrite, outRead, outWrite windows.Handle
	if err := windows.CreatePipe(&inRead, &inWrite, nil, 0); err != nil {
		return nil, core.E(core.CodeProcessFailed, fmt.Errorf("create input pipe: %w", err))
	}
	if err := windows.CreatePipe(&outRead, &outWrite, nil, 0); err != nil {
		closeHandles(inRead, inWrite)
		return nil, core.E(core.CodeProcessFailed, fmt.Errorf("create output pipe: %w", err))
	}
	var console windows.Handle
	size := windows.Coord{X: int16(c.Cols), Y: int16(c.Rows)} //nolint:gosec // bounded by MaxPTYSize
	err := windows.CreatePseudoConsole(size, inRead, outWrite, 0, &console)
	// The pseudo console keeps its own copies of its ends of the pipes.
	closeHandles(inRead, outWrite)
	if err != nil {
		closeHandles(inWrite, outRead)
		return nil, core.E(core.CodeProcessFailed, fmt.Errorf("create pseudo console: %w", err))
	}
	p := &PTY{
		in:      os.NewFile(uintptr(inWrite), "pty-input"),
		out:     os.NewFile(uintptr(outRead), "pty-output"),
		console: console,
		done:    make(chan struct{}),
	}
	if err := p.spawn(c); err != nil {
		p.closeConsole()
		_ = p.in.Close()
		_ = p.out.Close()
		return nil, err
	}
	go p.wait()
	return p, nil
}

func (p *PTY) spawn(c PTYCmd) error {
	program, err1 := windows.UTF16PtrFromString(c.Program)
	cmdLine, err2 := windows.UTF16PtrFromString(windows.ComposeCommandLine(append([]string{c.Program}, c.Args...)))
	dir, err3 := windows.UTF16PtrFromString(c.Dir)
	env, err4 := envBlock(mergeEnv(os.Environ(), c.Env))
	if err := errors.Join(err1, err2, err3, err4); err != nil {
		return core.E(core.CodeInvalidArgument, err, "field", "program")
	}
	attrs, err := windows.NewProcThreadAttributeList(1)
	if err != nil {
		return core.E(core.CodeProcessFailed, fmt.Errorf("attribute list: %w", err))
	}
	defer attrs.Delete()
	// The attribute value is the pseudo console handle itself.
	value := *(*unsafe.Pointer)(unsafe.Pointer(&p.console)) //nolint:gosec // HPCON passed by value, as documented
	if err := attrs.Update(windows.PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, value, unsafe.Sizeof(p.console)); err != nil {
		return core.E(core.CodeProcessFailed, fmt.Errorf("attach pseudo console: %w", err))
	}
	si := windows.StartupInfoEx{ProcThreadAttributeList: attrs.List()}
	si.Cb = uint32(unsafe.Sizeof(si))
	// Empty standard handles: the program must talk to the pseudo console,
	// never to handles NEXORA itself may have.
	si.Flags = windows.STARTF_USESTDHANDLES
	var pi windows.ProcessInformation
	flags := uint32(windows.EXTENDED_STARTUPINFO_PRESENT | windows.CREATE_UNICODE_ENVIRONMENT | windows.CREATE_SUSPENDED)
	if err := windows.CreateProcess(program, cmdLine, nil, nil, false, flags, &env[0], dir, &si.StartupInfo, &pi); err != nil {
		return core.E(core.CodeProcessFailed, err, "program", filepath.Base(c.Program))
	}
	defer closeHandles(pi.Thread)
	// The program starts suspended so that it is in the job before it runs.
	job, err := newKillOnCloseJob()
	if err == nil {
		err = windows.AssignProcessToJobObject(job, pi.Process)
	}
	if err == nil {
		_, err = windows.ResumeThread(pi.Thread)
	}
	if err != nil {
		_ = windows.TerminateProcess(pi.Process, 1)
		closeHandles(pi.Process, job)
		return core.E(core.CodeProcessFailed, err, "program", filepath.Base(c.Program))
	}
	p.process, p.job, p.pid = pi.Process, job, int(pi.ProcessId)
	return nil
}

// envBlock encodes env as a Windows Unicode environment block.
func envBlock(env []string) ([]uint16, error) {
	var block []uint16
	for _, kv := range env {
		for _, r := range kv {
			if r == 0 {
				return nil, errors.New("environment variable contains NUL")
			}
		}
		block = append(block, utf16.Encode([]rune(kv))...)
		block = append(block, 0)
	}
	return append(block, 0), nil
}

func (p *PTY) wait() {
	_, _ = windows.WaitForSingleObject(p.process, windows.INFINITE)
	var code uint32
	if err := windows.GetExitCodeProcess(p.process, &code); err == nil {
		p.mu.Lock()
		p.exitCode = int(int32(code)) //nolint:gosec // exit codes are 32-bit signed values
		p.mu.Unlock()
	}
	// The output pipe only ends once the pseudo console is closed; closing
	// it after the program ended lets the reader drain the last output.
	p.closeConsole()
	close(p.done)
}

func (p *PTY) closeConsole() {
	p.consoleMu.Lock()
	defer p.consoleMu.Unlock()
	if !p.consoleClosed {
		p.consoleClosed = true
		windows.ClosePseudoConsole(p.console)
	}
}

// Read reads output of the terminal (VT sequences, UTF-8). It returns an
// error once the program has ended and its output is drained, or after Close.
func (p *PTY) Read(b []byte) (int, error) { return p.out.Read(b) }

// Write sends input to the terminal as is.
func (p *PTY) Write(b []byte) (int, error) { return p.in.Write(b) }

// Resize changes the size of the terminal.
func (p *PTY) Resize(cols, rows int) error {
	if !validSize(cols, rows) {
		return core.E(core.CodeInvalidArgument, nil, "field", "size")
	}
	size := windows.Coord{X: int16(cols), Y: int16(rows)} //nolint:gosec // bounded by MaxPTYSize
	p.consoleMu.Lock()
	defer p.consoleMu.Unlock()
	if p.consoleClosed {
		return nil // the program has ended: nothing to resize
	}
	if err := windows.ResizePseudoConsole(p.console, size); err != nil {
		return core.E(core.CodeProcessFailed, fmt.Errorf("resize pseudo console: %w", err))
	}
	return nil
}

// Pid returns the process identifier of the program.
func (p *PTY) Pid() int { return p.pid }

// Done is closed when the program has ended.
func (p *PTY) Done() <-chan struct{} { return p.done }

// ExitCode returns the exit code of the program, once Done is closed.
func (p *PTY) ExitCode() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.exitCode
}

// GracefulClose is how long Close lets the programs of the terminal end
// by themselves before killing them.
const GracefulClose = 2 * time.Second

// Close ends the program and its descendants and releases the terminal.
// Closing the pseudo console first sends CTRL_CLOSE_EVENT to the programs
// attached to it, which may exit cleanly; whatever still runs after
// GracefulClose is killed with the Job Object. The output must keep being
// read meanwhile.
func (p *PTY) Close() error {
	p.closeOnce.Do(func() {
		consoleClosed := make(chan struct{})
		go func() {
			p.closeConsole()
			close(consoleClosed)
		}()
		select {
		case <-p.done:
		case <-time.After(GracefulClose):
		}
		_ = windows.TerminateJobObject(p.job, 1)
		// Closing the output also releases a pseudo console waiting for its
		// output to be read.
		_ = p.out.Close()
		<-p.done
		<-consoleClosed
		_ = p.in.Close()
		closeHandles(p.job, p.process)
	})
	return nil
}

func closeHandles(handles ...windows.Handle) {
	for _, h := range handles {
		if h != 0 && h != windows.InvalidHandle {
			_ = windows.CloseHandle(h)
		}
	}
}
