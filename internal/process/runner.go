package process

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode/utf16"
	"unicode/utf8"

	"golang.org/x/sync/semaphore"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
)

// Default limits.
const (
	DefaultTimeout   = 2 * time.Minute
	DefaultMaxOutput = 16 << 20 // bytes per stream
	// waitDelay bounds the wait for the output pipes after the process was
	// killed (a grandchild may keep them open).
	waitDelay = 3 * time.Second
)

// Encoding is the character encoding of a program's output.
type Encoding int

// Supported encodings.
const (
	UTF8    Encoding = iota // invalid sequences become U+FFFD
	UTF16LE                 // wsl.exe and some Windows tools
	// Raw keeps the bytes as they are (binary output, such as a file read
	// from a Git object). OnLine is not called.
	Raw
)

// Stream identifies an output stream.
type Stream int

// Output streams.
const (
	Stdout Stream = iota
	Stderr
)

// Cmd describes a program to run. There is no shell: Program is resolved to
// an absolute path and Args are passed as separate arguments. Callers must
// put "--" before any user-supplied path and validate Git references.
type Cmd struct {
	Program string
	Args    []string
	Dir     string            // working directory, validated by pathguard
	Env     map[string]string // variables added to the inherited environment
	// CleanEnv replaces the inherited environment by a minimal set (PATH,
	// system and user folders) before adding Env.
	CleanEnv  bool
	Stdin     io.Reader
	Timeout   time.Duration // 0 = DefaultTimeout, < 0 = none
	MaxOutput int           // bytes per stream, 0 = DefaultMaxOutput
	Encoding  Encoding
	// OnLine, when set, receives each output line as soon as it is read
	// (UTF-8 output only), one call at a time. The output is still captured
	// in the Result.
	OnLine func(Stream, string)
	// Category limits how many commands of the same kind run at once (see
	// Runner.SetLimit). Empty means unlimited.
	Category string
}

// Result is the outcome of a finished command.
type Result struct {
	ExitCode int
	Stdout   string
	Stderr   string
	Duration time.Duration
}

// Runner runs external programs safely. It is safe for concurrent use.
type Runner struct {
	logger *slog.Logger

	mu     sync.Mutex
	paths  map[string]string // program name -> resolved path
	limits map[string]*semaphore.Weighted
}

// NewRunner returns a Runner that logs to logger.
func NewRunner(logger *slog.Logger) *Runner {
	return &Runner{
		logger: core.ModuleLogger(logger, "process"),
		paths:  map[string]string{},
		limits: map[string]*semaphore.Weighted{},
	}
}

// SetLimit allows at most n concurrent commands of category.
func (r *Runner) SetLimit(category string, n int64) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.limits[category] = semaphore.NewWeighted(n)
}

// ResetCache forgets the resolved program paths (after a settings change
// that points to another executable).
func (r *Runner) ResetCache() {
	r.mu.Lock()
	defer r.mu.Unlock()
	clear(r.paths)
}

// LookPath resolves program to an absolute path, caching the result. A
// program found only in the current directory is refused.
func (r *Runner) LookPath(program string) (string, error) {
	if program == "" {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "program")
	}
	r.mu.Lock()
	cached, ok := r.paths[program]
	r.mu.Unlock()
	if ok {
		return cached, nil
	}

	var resolved string
	if filepath.IsAbs(program) {
		cleaned, err := pathguard.Clean(program)
		if err != nil {
			return "", err
		}
		info, err := os.Stat(cleaned) //nolint:gosec // checking the program the caller chose to run
		if err != nil || info.IsDir() {
			return "", core.E(core.CodeProcessNotFound, err, "program", filepath.Base(program))
		}
		resolved = cleaned
	} else {
		if strings.ContainsAny(program, `/\`) {
			return "", core.E(core.CodeInvalidArgument, nil, "field", "program")
		}
		path, err := exec.LookPath(program)
		if err != nil {
			// exec.ErrDot: found only relative to the current directory.
			return "", core.E(core.CodeProcessNotFound, err, "program", program)
		}
		resolved = path
	}
	r.mu.Lock()
	r.paths[program] = resolved
	r.mu.Unlock()
	return resolved, nil
}

// Run starts the command, waits for it and returns its output. A non-zero
// exit code returns both the Result and a PROCESS_FAILED error.
func (r *Runner) Run(ctx context.Context, c Cmd) (Result, error) {
	path, err := r.LookPath(c.Program)
	if err != nil {
		return Result{}, err
	}
	dir := c.Dir
	if dir != "" {
		if dir, err = pathguard.Clean(dir); err != nil {
			return Result{}, err
		}
	}

	if c.Category != "" {
		r.mu.Lock()
		sem := r.limits[c.Category]
		r.mu.Unlock()
		if sem != nil {
			if err := sem.Acquire(ctx, 1); err != nil {
				return Result{}, core.AsAppError(err)
			}
			defer sem.Release(1)
		}
	}

	timeout := c.Timeout
	if timeout == 0 {
		timeout = DefaultTimeout
	}
	runCtx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	if timeout > 0 {
		var cancelTimeout context.CancelFunc
		runCtx, cancelTimeout = context.WithTimeoutCause(runCtx, timeout, errTimeout)
		defer cancelTimeout()
	}

	maxOutput := c.MaxOutput
	if maxOutput <= 0 {
		maxOutput = DefaultMaxOutput
	}
	stdout := &capture{max: maxOutput, onOverflow: func() { cancel(errTooLarge) }}
	stderr := &capture{max: maxOutput, onOverflow: func() { cancel(errTooLarge) }}
	if c.OnLine != nil && c.Encoding == UTF8 {
		// stdout and stderr are copied by separate goroutines: serialise the
		// callback so that callers never need their own locking.
		var lineMu sync.Mutex
		emit := func(stream Stream, s string) {
			lineMu.Lock()
			defer lineMu.Unlock()
			c.OnLine(stream, s)
		}
		stdout.lines = &lineSplitter{fn: func(s string) { emit(Stdout, s) }}
		stderr.lines = &lineSplitter{fn: func(s string) { emit(Stderr, s) }}
	}

	cmd := exec.CommandContext(runCtx, path, c.Args...) //nolint:gosec // resolved absolute path, no shell
	cmd.Dir = dir
	cmd.Env = buildEnv(c.CleanEnv, c.Env)
	cmd.Stdin = c.Stdin
	cmd.Stdout = stdout
	cmd.Stderr = stderr
	cmd.WaitDelay = waitDelay
	tree := prepareTree(cmd)

	start := time.Now()
	logger := r.logger.With(slog.String("program", filepath.Base(path)), slog.Int("args", len(c.Args)))
	if err := cmd.Start(); err != nil {
		tree.release()
		return Result{}, core.E(core.CodeProcessFailed, err, "program", filepath.Base(path))
	}
	if err := tree.attach(cmd.Process); err != nil {
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
		tree.release()
		return Result{}, core.E(core.CodeProcessFailed, err, "program", filepath.Base(path))
	}
	waitErr := cmd.Wait()
	tree.release() // kills any process left in the tree
	stdout.flush()
	stderr.flush()

	res := Result{
		ExitCode: -1,
		Stdout:   decode(stdout.buf.Bytes(), c.Encoding),
		Stderr:   decode(stderr.buf.Bytes(), c.Encoding),
		Duration: time.Since(start),
	}
	if cmd.ProcessState != nil {
		res.ExitCode = cmd.ProcessState.ExitCode()
	}

	err = classify(runCtx, ctx, waitErr, res, filepath.Base(path))
	logger.Debug("process finished",
		slog.Int("exit", res.ExitCode),
		slog.Duration("duration", res.Duration),
		slog.String("code", string(core.CodeOf(err))))
	return res, err
}

var (
	errTimeout  = errors.New("process timeout")
	errTooLarge = errors.New("process output too large")
)

func classify(runCtx, parent context.Context, waitErr error, res Result, program string) error {
	switch cause := context.Cause(runCtx); {
	case errors.Is(cause, errTooLarge):
		return core.E(core.CodeProcessOutputTooLarge, waitErr, "program", program)
	case parent.Err() != nil:
		return core.AsAppError(parent.Err())
	case errors.Is(cause, errTimeout):
		return core.E(core.CodeProcessTimeout, waitErr, "program", program)
	case waitErr == nil:
		return nil
	case res.ExitCode > 0:
		return core.E(core.CodeProcessFailed, waitErr, "program", program, "exitCode", strconv.Itoa(res.ExitCode))
	default:
		return core.E(core.CodeProcessFailed, waitErr, "program", program)
	}
}

// Environment variables kept by CleanEnv.
var minimalEnv = []string{
	"PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "TEMP", "TMP", "TMPDIR",
	"HOME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA",
	"PROGRAMFILES", "PROGRAMFILES(X86)", "LANG", "LC_ALL", "USER", "USERNAME", "LOGNAME", "SHELL",
}

func buildEnv(clean bool, extra map[string]string) []string {
	base := os.Environ()
	if clean {
		kept := base[:0:0]
		for _, kv := range base {
			name, _, _ := strings.Cut(kv, "=")
			for _, allowed := range minimalEnv {
				if strings.EqualFold(name, allowed) {
					kept = append(kept, kv)
					break
				}
			}
		}
		base = kept
	}
	for k, v := range extra {
		base = append(base, k+"="+v)
	}
	return base
}

// capture stores output up to max bytes and reports overflow once.
type capture struct {
	mu         sync.Mutex
	buf        bytes.Buffer
	max        int
	overflowed bool
	onOverflow func()
	lines      *lineSplitter
}

func (c *capture) Write(p []byte) (int, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.lines != nil {
		c.lines.write(p)
	}
	room := c.max - c.buf.Len()
	if len(p) > room {
		c.buf.Write(p[:max(room, 0)])
		if !c.overflowed {
			c.overflowed = true
			c.onOverflow()
		}
		return len(p), nil
	}
	c.buf.Write(p)
	return len(p), nil
}

func (c *capture) flush() {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.lines != nil {
		c.lines.flush()
	}
}

type lineSplitter struct {
	pending []byte
	fn      func(string)
}

// write splits on "\n", "\r\n" and a lone "\r": progress meters (git
// fetch) rewrite their line with "\r".
func (l *lineSplitter) write(p []byte) {
	l.pending = append(l.pending, p...)
	for {
		i := bytes.IndexAny(l.pending, "\r\n")
		if i < 0 {
			return
		}
		next := i + 1
		if l.pending[i] == '\r' {
			if i+1 == len(l.pending) {
				return // "\r\n" may be split across two writes
			}
			if l.pending[i+1] == '\n' {
				next++
			}
		}
		l.fn(decode(l.pending[:i], UTF8))
		l.pending = l.pending[next:]
	}
}

func (l *lineSplitter) flush() {
	if len(l.pending) > 0 {
		l.fn(decode(l.pending, UTF8))
		l.pending = nil
	}
}

func decode(b []byte, enc Encoding) string {
	if enc == UTF16LE {
		b = bytes.TrimPrefix(b, []byte{0xFF, 0xFE})
		units := make([]uint16, len(b)/2)
		for i := range units {
			units[i] = uint16(b[2*i]) | uint16(b[2*i+1])<<8
		}
		return string(utf16.Decode(units))
	}
	if enc == Raw || utf8.Valid(b) {
		return string(b)
	}
	return strings.ToValidUTF8(string(b), "\uFFFD")
}

// String describes the command for errors; arguments are not included as
// they may contain user data.
func (c Cmd) String() string {
	return fmt.Sprintf("%s (%d args)", filepath.Base(c.Program), len(c.Args))
}
