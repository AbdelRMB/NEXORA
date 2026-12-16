package editors

import (
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// Kind is the family of an editor: it decides the command line.
type Kind string

// Editor kinds.
const (
	KindVSCode       Kind = "vscode" // VS Code and its forks (Cursor)
	KindJetBrains    Kind = "jetbrains"
	KindVisualStudio Kind = "visualstudio"
	KindSublime      Kind = "sublime"
	KindCustom       Kind = "custom"
)

// Editor is an installed editor.
type Editor struct {
	ID   string // stable: "vscode", "cursor", "jetbrains:goland"…
	Name string // product name, not translated
	Kind Kind
	Path string // absolute path of the executable
	// Args is the custom command line (KindCustom) with {path}, {file},
	// {line} and {column}.
	Args []string
}

// Target is what to open: a folder, or a file (in its project folder) at a
// position.
type Target struct {
	Folder string // project folder; always set
	File   string // file to show, empty: the folder only
	Line   int
	Column int
}

// MaxCustomCommand bounds the custom command line, in characters.
const MaxCustomCommand = 1024

// System is what detection reads; replaced by tests.
type System struct {
	Getenv func(string) string
	IsFile func(string) bool
	Glob   func(string) ([]string, error)
}

// DefaultSystem reads the real computer.
func DefaultSystem() System {
	return System{
		Getenv: os.Getenv,
		IsFile: func(p string) bool {
			info, err := os.Stat(p)
			return err == nil && info.Mode().IsRegular()
		},
		Glob: filepath.Glob,
	}
}

// jetBrainsIDEs maps the executable of a JetBrains IDE to its ID and name.
var jetBrainsIDEs = []struct{ exe, id, name string }{
	{"idea64.exe", "jetbrains:idea", "IntelliJ IDEA"},
	{"goland64.exe", "jetbrains:goland", "GoLand"},
	{"webstorm64.exe", "jetbrains:webstorm", "WebStorm"},
	{"pycharm64.exe", "jetbrains:pycharm", "PyCharm"},
	{"rider64.exe", "jetbrains:rider", "Rider"},
	{"clion64.exe", "jetbrains:clion", "CLion"},
	{"phpstorm64.exe", "jetbrains:phpstorm", "PhpStorm"},
	{"rustrover64.exe", "jetbrains:rustrover", "RustRover"},
	{"rubymine64.exe", "jetbrains:rubymine", "RubyMine"},
	{"datagrip64.exe", "jetbrains:datagrip", "DataGrip"},
}

// Detect lists the editors installed on Windows, in the order they are
// offered. custom, when not empty, adds the custom command line.
func Detect(sys System, custom string) []Editor {
	var out []Editor
	seen := map[string]bool{}
	add := func(e Editor) {
		if !seen[e.ID] && filepath.IsAbs(e.Path) && sys.IsFile(e.Path) {
			seen[e.ID] = true
			out = append(out, e)
		}
	}
	local, programs, programsX86 := sys.Getenv("LOCALAPPDATA"), sys.Getenv("ProgramFiles"), sys.Getenv("ProgramFiles(x86)")
	if local != "" || programs != "" {
		for _, dir := range []string{filepath.Join(local, "Programs", "Microsoft VS Code"), filepath.Join(programs, "Microsoft VS Code")} {
			add(Editor{ID: "vscode", Name: "Visual Studio Code", Kind: KindVSCode, Path: filepath.Join(dir, "Code.exe")})
		}
		add(Editor{ID: "cursor", Name: "Cursor", Kind: KindVSCode, Path: filepath.Join(local, "Programs", "cursor", "Cursor.exe")})
		// JetBrains: standalone installs, or the Toolbox's.
		var candidates []string
		for _, pattern := range []string{
			filepath.Join(programs, "JetBrains", "*", "bin", "*64.exe"),
			filepath.Join(local, "Programs", "*", "bin", "*64.exe"),
			filepath.Join(local, "JetBrains", "Toolbox", "apps", "*", "*", "*", "bin", "*64.exe"),
		} {
			matches, _ := sys.Glob(pattern)
			candidates = append(candidates, matches...)
		}
		slices.Sort(candidates)
		slices.Reverse(candidates) // newest version folders first
		var ides []Editor
		found := map[string]bool{}
		for _, path := range candidates {
			base := strings.ToLower(filepath.Base(path))
			for _, ide := range jetBrainsIDEs {
				if base == ide.exe && !found[ide.id] && sys.IsFile(path) {
					found[ide.id] = true
					ides = append(ides, Editor{ID: ide.id, Name: ide.name, Kind: KindJetBrains, Path: path})
				}
			}
		}
		slices.SortFunc(ides, func(a, b Editor) int { return strings.Compare(a.Name, b.Name) })
		for _, e := range ides {
			add(e)
		}
		for _, root := range []string{programs, programsX86} {
			matches, _ := sys.Glob(filepath.Join(root, "Microsoft Visual Studio", "*", "*", "Common7", "IDE", "devenv.exe"))
			slices.Sort(matches)
			slices.Reverse(matches)
			for _, m := range matches {
				add(Editor{ID: "visualstudio", Name: "Visual Studio", Kind: KindVisualStudio, Path: m})
			}
		}
		add(Editor{ID: "sublime", Name: "Sublime Text", Kind: KindSublime, Path: filepath.Join(programs, "Sublime Text", "sublime_text.exe")})
	}
	if e, err := ParseCustom(custom); err == nil && custom != "" {
		if sys.IsFile(e.Path) {
			out = append(out, e)
		}
	}
	return out
}

// ParseCustom reads a custom command line: an absolute executable (.exe)
// followed by arguments, with the placeholders {path} (the project
// folder), {file}, {line} and {column}. Without placeholder, the folder is
// added at the end.
func ParseCustom(command string) (Editor, error) {
	command = strings.TrimSpace(command)
	if command == "" {
		return Editor{}, core.E(core.CodeInvalidArgument, nil, "field", "command")
	}
	if len(command) > MaxCustomCommand || strings.ContainsRune(command, 0) {
		return Editor{}, core.E(core.CodeInvalidArgument, nil, "field", "command")
	}
	args, err := splitArgs(command)
	if err != nil || len(args) == 0 {
		return Editor{}, core.E(core.CodeInvalidArgument, err, "field", "command")
	}
	program := args[0]
	if !filepath.IsAbs(program) {
		return Editor{}, core.E(core.CodePathInvalid, nil, "path", program)
	}
	if !strings.EqualFold(filepath.Ext(program), ".exe") {
		// Batch files run through cmd.exe, which would interpret arguments.
		return Editor{}, core.E(core.CodeInvalidArgument, nil, "field", "command")
	}
	rest := args[1:]
	if !slices.ContainsFunc(rest, func(a string) bool { return strings.Contains(a, "{path}") || strings.Contains(a, "{file}") }) {
		rest = append(rest, "{path}")
	}
	return Editor{ID: "custom", Name: filepath.Base(program), Kind: KindCustom, Path: program, Args: rest}, nil
}

// Command returns the arguments that open target in e.
func (e Editor) Command(t Target) []string {
	pos := func(sep string) string {
		s := t.File
		if t.Line > 0 {
			s += sep + strconv.Itoa(t.Line)
			if t.Column > 0 {
				s += sep + strconv.Itoa(t.Column)
			}
		}
		return s
	}
	switch e.Kind {
	case KindVSCode:
		if t.File == "" {
			return []string{t.Folder}
		}
		return []string{t.Folder, "--goto", pos(":")}
	case KindJetBrains:
		if t.File == "" {
			return []string{t.Folder}
		}
		args := []string{t.Folder}
		if t.Line > 0 {
			args = append(args, "--line", strconv.Itoa(t.Line))
			if t.Column > 0 {
				args = append(args, "--column", strconv.Itoa(t.Column))
			}
		}
		return append(args, t.File)
	case KindVisualStudio:
		if t.File == "" {
			return []string{t.Folder}
		}
		return []string{"/Edit", t.File}
	case KindSublime:
		if t.File == "" {
			return []string{t.Folder}
		}
		return []string{t.Folder, pos(":")}
	default:
		file := t.File
		if file == "" {
			file = t.Folder
		}
		out := make([]string, 0, len(e.Args))
		for _, a := range e.Args {
			r := strings.NewReplacer("{path}", t.Folder, "{file}", file,
				"{line}", strconv.Itoa(max(t.Line, 1)), "{column}", strconv.Itoa(max(t.Column, 1)))
			out = append(out, r.Replace(a))
		}
		return out
	}
}

// Launcher starts a detached program (process.Runner.Launch).
type Launcher func(process.LaunchCmd) error

// Open opens target in e. Folder and file must be absolute; they are
// passed as separate arguments, never through a shell.
func Open(launch Launcher, e Editor, t Target) error {
	if !filepath.IsAbs(t.Folder) || t.File != "" && !filepath.IsAbs(t.File) {
		return core.E(core.CodeInvalidArgument, nil, "field", "path")
	}
	return launch(process.LaunchCmd{Program: e.Path, Args: e.Command(t), Dir: t.Folder})
}

// Pick returns the editor id among editors, or the first one when id is
// empty or not installed. ok is false when no editor is installed.
func Pick(editors []Editor, id string) (Editor, bool) {
	for _, e := range editors {
		if e.ID == id {
			return e, true
		}
	}
	if len(editors) == 0 {
		return Editor{}, false
	}
	return editors[0], true
}
