package git

import (
	"context"
	"io"
	"log/slog"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// ProcessCategory is the process.Runner category of git commands: the
// composition root bounds how many run at once.
const ProcessCategory = "git"

// Timeouts per kind of operation.
const (
	readTimeout    = 30 * time.Second
	networkTimeout = 5 * time.Minute
)

// opKind classifies a command: it selects the options, the environment and
// the timeout.
type opKind int

const (
	// opRead never changes the repository: no optional lock is taken and
	// credential helpers never prompt.
	opRead opKind = iota
	// opWrite changes the repository locally.
	opWrite
	// opNetwork talks to a remote: the Git Credential Manager may show its
	// own window, never a terminal prompt.
	opNetwork
)

// command is one git invocation.
type command struct {
	kind  opKind
	dir   string   // repository folder, passed with -C
	args  []string // subcommand and its options, built by this package
	paths []string // user paths, always placed after "--"
	stdin io.Reader
	// exitOK lists exit codes other than 0 that are not failures
	// ("git diff --no-index" exits with 1 when the files differ).
	exitOK []int
	raw    bool // binary standard output
	// maxOutput bounds each output stream (0: the runner default).
	maxOutput int
	// progress receives the lines of the standard error as they come.
	progress func(string)
	// editor answers the editor prompts of git (rebase, merge --continue)
	// with the prepared message.
	editor bool
	// literal makes every path literal ("*", ":(exclude)"…): set for the
	// commands that receive user paths, after "--" or on the standard input.
	literal bool
}

// Git runs the git command line installed on the computer. It never uses a
// shell: arguments are passed separately, user paths follow "--" and
// reference names are validated first. It is safe for concurrent use.
type Git struct {
	runner  *process.Runner
	logger  *slog.Logger
	program string

	mu       sync.Mutex
	detected *Info

	locks repoLocks
}

// New returns a Git that runs the "git" found in the PATH.
func New(runner *process.Runner, logger *slog.Logger) *Git {
	return &Git{runner: runner, logger: core.ModuleLogger(logger, "git"), program: "git"}
}

// SetProgram selects the git to run: empty for the git found in the PATH,
// or an absolute path. The installation is detected again on next use.
func (g *Git) SetProgram(path string) {
	g.mu.Lock()
	if path == "" {
		path = "git"
	}
	g.program = path
	g.mu.Unlock()
	g.Reset()
}

// Reset forgets the detected installation (after Git was installed or
// updated, or the program path changed).
func (g *Git) Reset() {
	g.mu.Lock()
	g.detected = nil
	g.mu.Unlock()
	g.runner.ResetCache()
}

// globalArgs are placed before the subcommand of every invocation.
func globalArgs(kind opKind, dir string) []string {
	args := []string{"--no-pager", "-c", "core.quotepath=false", "-c", "color.ui=false"}
	if kind == opRead {
		args = append(args, "--no-optional-locks")
	}
	if dir != "" {
		args = append(args, "-C", dir)
	}
	return args
}

// environment returns the variables added to the inherited environment.
func environment(kind opKind) map[string]string {
	env := map[string]string{
		"GIT_TERMINAL_PROMPT": "0",
		// No program may ask for credentials either: an inherited
		// GIT_ASKPASS (VS Code sets one in its terminals) or SSH_ASKPASS
		// would wait for an answer typed elsewhere. An empty value turns
		// them off, and also wins over core.askPass. Credentials come from
		// the credential helper (Git Credential Manager) only.
		"GIT_ASKPASS":         "",
		"SSH_ASKPASS":         "",
		"SSH_ASKPASS_REQUIRE": "never",
		// Messages are parsed: they must not be translated.
		"LC_ALL": "C",
	}
	switch kind {
	case opRead:
		env["GIT_OPTIONAL_LOCKS"] = "0"
		env["GCM_INTERACTIVE"] = "never"
	case opNetwork:
		env["GCM_INTERACTIVE"] = "auto"
	case opWrite:
		env["GCM_INTERACTIVE"] = "never"
	}
	return env
}

func timeout(kind opKind) time.Duration {
	if kind == opNetwork {
		return networkTimeout
	}
	return readTimeout
}

// argv builds the full argument list of c. dir must already be clean.
func argv(c command, dir string) []string {
	args := append(globalArgs(c.kind, dir), c.args...)
	if c.paths != nil {
		args = append(args, "--")
		args = append(args, c.paths...)
	}
	return args
}

// run executes c with an installation of git that was checked first.
func (g *Git) run(ctx context.Context, c command) (process.Result, error) {
	info, err := g.Detect(ctx)
	if err != nil {
		return process.Result{}, err
	}
	dir := ""
	if c.dir != "" {
		if dir, err = pathguard.Clean(c.dir); err != nil {
			return process.Result{}, err
		}
	}
	env := environment(c.kind)
	if c.literal || c.paths != nil {
		env["GIT_LITERAL_PATHSPECS"] = "1"
	}
	if c.editor {
		// Run by the shell of Git: keeps the message git prepared.
		env["GIT_EDITOR"] = "true"
		env["GIT_SEQUENCE_EDITOR"] = "true"
	}
	cmd := process.Cmd{
		Program:   info.Path,
		Args:      argv(c, dir),
		Env:       env,
		Stdin:     c.stdin,
		Timeout:   timeout(c.kind),
		Category:  ProcessCategory,
		MaxOutput: c.maxOutput,
	}
	if c.raw {
		cmd.Encoding = process.Raw
	}
	if c.progress != nil {
		cmd.OnLine = func(stream process.Stream, line string) {
			if stream == process.Stderr {
				c.progress(Redact(line))
			}
		}
	}
	res, err := g.runner.Run(ctx, cmd)
	if err != nil && slices.Contains(c.exitOK, res.ExitCode) && core.CodeOf(err) == core.CodeProcessFailed {
		return res, nil
	}
	if err != nil {
		return res, classify(err, res)
	}
	return res, nil
}

// write runs a command that changes the repository at c.dir, after the
// other writes of the same repository (reads never wait). A lock left by
// another program is reported as GIT_LOCKED before git is even started.
func (g *Git) write(ctx context.Context, c command) (process.Result, error) {
	unlock, err := g.locks.lock(ctx, c.dir)
	if err != nil {
		return process.Result{}, err
	}
	defer unlock()
	if indexLocked(c.dir) {
		return process.Result{}, core.E(core.CodeGitLocked, nil)
	}
	return g.run(ctx, c)
}

// classify turns a failed git command into a stable error code, from its
// standard error output.
func classify(err error, res process.Result) error {
	appErr := core.AsAppError(err)
	if appErr.Code != core.CodeProcessFailed {
		return appErr // timeout, cancellation, output too large
	}
	// Most messages are on the standard error; "nothing to commit" is on
	// the standard output.
	text := strings.ToLower(res.Stderr + "\n" + res.Stdout)
	for _, rule := range stderrRules {
		for _, pattern := range rule.patterns {
			if strings.Contains(text, pattern) {
				return core.E(rule.code, err, "output", Output(res))
			}
		}
	}
	return core.E(core.CodeGitFailed, err, "output", Output(res))
}

// maxOutputParam bounds the git output kept in an error.
const maxOutputParam = 4000

// Output is what git printed (hooks included), with the credentials of URLs
// removed, for an error shown to the user.
func Output(res process.Result) string {
	out := strings.TrimSpace(res.Stderr)
	if stdout := strings.TrimSpace(res.Stdout); stdout != "" && !strings.Contains(out, stdout) {
		out = strings.TrimSpace(stdout + "\n" + out)
	}
	out = Redact(out)
	if len(out) > maxOutputParam {
		out = "…" + strings.ToValidUTF8(out[len(out)-maxOutputParam:], "")
	}
	return out
}

// credentials matches the user information of a URL (https://user:token@host).
var credentials = regexp.MustCompile(`([a-zA-Z][a-zA-Z0-9+.-]*://)[^/@\s]+@`)

// Redact removes the credentials written in URLs.
func Redact(s string) string {
	return credentials.ReplaceAllString(s, "${1}***@")
}

// stderrRules map git messages (LC_ALL=C, lower case) to codes. Order
// matters: authentication failures are followed by a generic "could not
// read from remote repository".
var stderrRules = []struct {
	code     core.ErrorCode
	patterns []string
}{
	{core.CodeGitDubiousOwnership, []string{"detected dubious ownership"}},
	{core.CodeGitIdentityMissing, []string{"please tell me who you are", "unable to auto-detect email address"}},
	{core.CodeGitDirty, []string{
		"your local changes to the following files would be overwritten", "please commit your changes or stash them",
		"you have unstaged changes", "your index contains uncommitted changes",
	}},
	{core.CodeGitNothingToCommit, []string{"nothing to commit", "no changes added to commit", "nothing added to commit"}},
	{core.CodeGitNoUpstream, []string{"has no upstream branch", "no upstream configured", "there is no tracking information"}},
	{core.CodeGitDiverged, []string{"not possible to fast-forward", "diverging branches", "need to specify how to reconcile"}},
	{core.CodeGitNotARepo, []string{"not a git repository"}},
	{core.CodeGitLocked, []string{".lock': file exists", "another git process seems to be running"}},
	{core.CodeGitConflict, []string{
		"needs merge", "you need to resolve your current index first",
		"would be overwritten by merge", "merge conflict", "conflict (",
	}},
	{core.CodeGitAuthRequired, []string{
		"authentication failed", "could not read username", "could not read password",
		"permission denied (publickey", "terminal prompts disabled", "invalid username or password",
	}},
	{core.CodeGitNonFastForward, []string{"non-fast-forward", "fetch first", "updates were rejected"}},
	{core.CodeGitNetwork, []string{
		"could not resolve host", "unable to access", "connection timed out", "connection refused",
		"could not read from remote repository", "failed to connect",
	}},
}
