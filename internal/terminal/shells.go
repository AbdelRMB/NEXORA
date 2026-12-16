package terminal

import (
	"context"
	"log/slog"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// ShellKind is a family of shells.
type ShellKind string

// Shell kinds. The interface names them; the backend only returns the kind.
const (
	ShellPwsh       ShellKind = "pwsh"       // PowerShell 7+
	ShellPowerShell ShellKind = "powershell" // Windows PowerShell 5.1
	ShellCmd        ShellKind = "cmd"
	ShellGitBash    ShellKind = "gitbash"
	ShellWSL        ShellKind = "wsl"
	ShellCustom     ShellKind = "custom"
)

// Shell is a shell that a terminal can run.
type Shell struct {
	// ID is stable between detections: the kind, "wsl:<distribution>" for
	// WSL.
	ID      string
	Kind    ShellKind
	Path    string
	Args    []string
	Version string // PowerShell 7 only, read from the executable
	Distro  string // WSL only
	Default bool
	// ErrorCode tells why a custom shell cannot be used; it is then never
	// started.
	ErrorCode core.ErrorCode
}

// CustomShell is the shell set by the user in the settings.
type CustomShell struct {
	Path string
	Args string // command line arguments, split like Windows does
}

// system abstracts what detection reads, for tests.
type system struct {
	getenv   func(string) string
	lookPath func(string) (string, error)
	// gitInstallPath reads the Git for Windows installation folder from the
	// registry ("" when absent).
	gitInstallPath func() string
	// fileVersion reads the version of an executable ("" when unknown).
	fileVersion func(path string) string
	// wslDistros lists the WSL distributions.
	wslDistros func(ctx context.Context) []string
}

// Detector finds the shells installed on the computer.
type Detector struct {
	sys    system
	runner *process.Runner
	logger *slog.Logger
}

// wslTimeout bounds "wsl.exe -l -q", which can start the WSL service.
const wslTimeout = 5 * time.Second

// NewDetector returns a detector of the shells of this computer.
func NewDetector(runner *process.Runner, logger *slog.Logger) *Detector {
	d := &Detector{runner: runner, logger: core.ModuleLogger(logger, "terminal")}
	d.sys = system{
		getenv:         os.Getenv,
		lookPath:       runner.LookPath,
		gitInstallPath: gitInstallPath,
		fileVersion:    fileVersion,
		wslDistros:     func(ctx context.Context) []string { return listWSL(ctx, runner, d.sys.getenv) },
	}
	return d
}

// Detect lists the shells, the default one first among PowerShell 7,
// Windows PowerShell and CMD. Outside Windows, the list is empty.
func (d *Detector) Detect(ctx context.Context, custom CustomShell) []Shell {
	if !isWindows {
		return nil
	}
	var shells []Shell
	add := func(s Shell, ok bool) {
		if ok {
			shells = append(shells, s)
		}
	}
	add(d.pwsh())
	add(d.windowsPowerShell())
	add(d.cmd())
	add(d.gitBash())
	for _, distro := range d.sys.wslDistros(ctx) {
		shells = append(shells, Shell{
			ID: "wsl:" + distro, Kind: ShellWSL, Distro: distro,
			Path: d.system32("wsl.exe"), Args: []string{"-d", distro},
		})
	}
	if custom.Path != "" {
		shells = append(shells, d.custom(custom))
	}
	for i := range shells {
		if shells[i].Kind == ShellPwsh || shells[i].Kind == ShellPowerShell || shells[i].Kind == ShellCmd {
			shells[i].Default = true
			break
		}
	}
	return shells
}

func (d *Detector) system32(name string) string {
	root := d.sys.getenv("SystemRoot")
	if root == "" {
		root = `C:\Windows`
	}
	return filepath.Join(root, "System32", name)
}

func isFile(path string) bool {
	if path == "" || !filepath.IsAbs(path) {
		return false
	}
	info, err := os.Lstat(path)
	// App execution aliases (Microsoft Store) are reparse points that only
	// Lstat can read.
	return err == nil && !info.IsDir()
}

func (d *Detector) pwsh() (Shell, bool) {
	candidates := []string{filepath.Join(d.sys.getenv("ProgramFiles"), "PowerShell", "7", "pwsh.exe")}
	if path, err := d.sys.lookPath("pwsh.exe"); err == nil {
		candidates = append(candidates, path)
	}
	// Microsoft Store installation.
	candidates = append(candidates, filepath.Join(d.sys.getenv("LOCALAPPDATA"), "Microsoft", "WindowsApps", "pwsh.exe"))
	for _, path := range candidates {
		if isFile(path) {
			return Shell{
				ID: string(ShellPwsh), Kind: ShellPwsh, Path: path, Args: []string{"-NoLogo"},
				Version: d.sys.fileVersion(path),
			}, true
		}
	}
	return Shell{}, false
}

func (d *Detector) windowsPowerShell() (Shell, bool) {
	path := d.system32(filepath.Join("WindowsPowerShell", "v1.0", "powershell.exe"))
	return Shell{ID: string(ShellPowerShell), Kind: ShellPowerShell, Path: path, Args: []string{"-NoLogo"}}, isFile(path)
}

func (d *Detector) cmd() (Shell, bool) {
	path := d.sys.getenv("ComSpec")
	if !isFile(path) {
		path = d.system32("cmd.exe")
	}
	return Shell{ID: string(ShellCmd), Kind: ShellCmd, Path: path}, isFile(path)
}

func (d *Detector) gitBash() (Shell, bool) {
	var candidates []string
	if dir := d.sys.gitInstallPath(); dir != "" {
		candidates = append(candidates, filepath.Join(dir, "bin", "bash.exe"))
	}
	candidates = append(candidates, filepath.Join(d.sys.getenv("ProgramFiles"), "Git", "bin", "bash.exe"))
	for _, path := range candidates {
		if isFile(path) {
			return Shell{ID: string(ShellGitBash), Kind: ShellGitBash, Path: path, Args: []string{"--login", "-i"}}, true
		}
	}
	return Shell{}, false
}

// executableExtensions are the programs accepted as custom shells.
var executableExtensions = []string{".exe", ".com"}

func (d *Detector) custom(c CustomShell) Shell {
	s := Shell{ID: string(ShellCustom), Kind: ShellCustom, Path: c.Path}
	args, err := splitArgs(c.Args)
	switch {
	case err != nil:
		s.ErrorCode = core.CodeInvalidArgument
	case !filepath.IsAbs(c.Path) || !slices.Contains(executableExtensions, strings.ToLower(filepath.Ext(c.Path))):
		s.ErrorCode = core.CodePathInvalid
	case !isFile(c.Path):
		s.ErrorCode = core.CodePathNotFound
	default:
		s.Args = args
	}
	return s
}

// distroPattern matches the WSL distribution names that are passed to
// wsl.exe as an argument.
var distroPattern = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`)

// parseWSLList reads the output of "wsl.exe -l -q": one distribution per
// line. Docker Desktop's internal distributions are not shells.
func parseWSLList(out string) []string {
	var distros []string
	for line := range strings.SplitSeq(out, "\n") {
		name := strings.TrimSpace(strings.TrimPrefix(line, "\ufeff"))
		if !distroPattern.MatchString(name) || strings.HasPrefix(name, "docker-desktop") ||
			slices.Contains(distros, name) {
			continue
		}
		distros = append(distros, name)
	}
	return distros
}

func listWSL(ctx context.Context, runner *process.Runner, getenv func(string) string) []string {
	root := getenv("SystemRoot")
	if root == "" {
		root = `C:\Windows`
	}
	wsl := filepath.Join(root, "System32", "wsl.exe")
	if !isFile(wsl) {
		return nil
	}
	res, err := runner.Run(ctx, process.Cmd{
		Program: wsl, Args: []string{"-l", "-q"}, Encoding: process.UTF16LE, Timeout: wslTimeout,
	})
	if err != nil {
		return nil // WSL not installed or without distributions
	}
	return parseWSLList(res.Stdout)
}
