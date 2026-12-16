package editors

import (
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

func fakeSystem(files ...string) System {
	return System{
		Getenv: func(k string) string {
			return map[string]string{
				"LOCALAPPDATA": `C:\Users\me\AppData\Local`, "ProgramFiles": `C:\Program Files`,
				"ProgramFiles(x86)": `C:\Program Files (x86)`,
			}[k]
		},
		IsFile: func(p string) bool { return slices.Contains(files, p) },
		Glob: func(pattern string) ([]string, error) {
			var out []string
			for _, f := range files {
				if ok, _ := filepath.Match(pattern, f); ok {
					out = append(out, f)
				}
			}
			return out, nil
		},
	}
}

func TestDetect(t *testing.T) {
	if runtime.GOOS != "windows" {
		t.Skip("Windows paths")
	}
	got := Detect(fakeSystem(
		`C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe`,
		`C:\Users\me\AppData\Local\Programs\cursor\Cursor.exe`,
		`C:\Program Files\JetBrains\GoLand 2025.3\bin\goland64.exe`,
		`C:\Program Files\JetBrains\GoLand 2026.1\bin\goland64.exe`,
		`C:\Users\me\AppData\Local\Programs\WebStorm\bin\webstorm64.exe`,
		`C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\devenv.exe`,
		`C:\Program Files\Sublime Text\sublime_text.exe`,
		`C:\tools\hx.exe`,
	), `C:\tools\hx.exe --line {line} "{file}"`)
	var ids []string
	for _, e := range got {
		ids = append(ids, e.ID)
	}
	want := []string{"vscode", "cursor", "jetbrains:goland", "jetbrains:webstorm", "visualstudio", "sublime", "custom"}
	if !slices.Equal(ids, want) {
		t.Fatalf("ids = %v, want %v", ids, want)
	}
	if !strings.Contains(got[2].Path, "2026.1") {
		t.Errorf("GoLand: newest version expected, got %s", got[2].Path)
	}
}

func TestCommands(t *testing.T) {
	folder, file := filepath.Join(t.TempDir(), "app"), filepath.Join(t.TempDir(), "app", "main.go")
	folderOnly := Target{Folder: folder}
	atLine := Target{Folder: folder, File: file, Line: 12, Column: 5}
	custom, err := ParseCustom(`"` + filepath.Join(t.TempDir(), "My Editor", "ed.exe") + `" --line {line} {file}`)
	if err != nil {
		t.Fatal(err)
	}
	cases := []struct {
		e    Editor
		t    Target
		want []string
	}{
		{Editor{Kind: KindVSCode}, folderOnly, []string{folder}},
		{Editor{Kind: KindVSCode}, atLine, []string{folder, "--goto", file + ":12:5"}},
		{Editor{Kind: KindJetBrains}, atLine, []string{folder, "--line", "12", "--column", "5", file}},
		{Editor{Kind: KindVisualStudio}, atLine, []string{"/Edit", file}},
		{Editor{Kind: KindSublime}, atLine, []string{folder, file + ":12:5"}},
		{custom, atLine, []string{"--line", "12", file}},
		{custom, folderOnly, []string{"--line", "1", folder}},
	}
	for i, tc := range cases {
		if got := tc.e.Command(tc.t); !slices.Equal(got, tc.want) {
			t.Errorf("%d: got %q, want %q", i, got, tc.want)
		}
	}
}

func TestParseCustom(t *testing.T) {
	abs := filepath.Join(t.TempDir(), "ed.exe")
	if e, err := ParseCustom(abs); err != nil || !slices.Equal(e.Args, []string{"{path}"}) {
		t.Errorf("no placeholder: %+v, %v", e, err)
	}
	for _, bad := range []string{"", "ed.exe {path}", filepath.Join(t.TempDir(), "code.cmd") + " {path}", strings.Repeat("x", MaxCustomCommand+1)} {
		if _, err := ParseCustom(bad); err == nil {
			t.Errorf("%q accepted", bad)
		}
	}
}

func TestOpenAndPick(t *testing.T) {
	var launched process.LaunchCmd
	launch := func(c process.LaunchCmd) error { launched = c; return nil }
	e := Editor{ID: "vscode", Kind: KindVSCode, Path: `C:\Code.exe`}
	folder := t.TempDir()
	if err := Open(launch, e, Target{Folder: folder}); err != nil || launched.Program != e.Path || launched.Dir != folder {
		t.Errorf("open: %+v, %v", launched, err)
	}
	if err := Open(launch, e, Target{Folder: "relative"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("relative folder: %v", err)
	}
	list := []Editor{{ID: "vscode"}, {ID: "sublime"}}
	if got, _ := Pick(list, "sublime"); got.ID != "sublime" {
		t.Error("pick by id")
	}
	if got, _ := Pick(list, "gone"); got.ID != "vscode" {
		t.Error("pick falls back to the first")
	}
	if _, ok := Pick(nil, ""); ok {
		t.Error("pick without editor")
	}
}
