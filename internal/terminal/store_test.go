package terminal

import (
	"context"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

func TestProfilesAndApprovals(t *testing.T) {
	d := testdb.Open(t)
	ctx := context.Background()
	s := NewStore(d, core.SystemClock{})

	for _, bad := range []Profile{
		{Name: "", Kind: "general", DirMode: "project"},
		{Name: "x", Kind: "nope", DirMode: "project"},
		{Name: "x", Kind: "general", DirMode: "relative", DirValue: "../escape"},
		{Name: "x", Kind: "general", DirMode: "relative", DirValue: `C:\abs`},
		{Name: "x", Kind: "general", DirMode: "project", Env: map[string]string{"BAD-NAME": "1"}},
		{Name: "x", Kind: "general", DirMode: "project", Startup: "a\nb"},
	} {
		if _, err := s.SaveProfile(ctx, bad); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("%+v accepted: %v", bad, err)
		}
	}
	p, err := s.SaveProfile(ctx, Profile{Name: "Web", Kind: "frontend", DirMode: "relative", DirValue: "web", Startup: "pnpm dev", Env: map[string]string{"PORT": "3000"}})
	if err != nil || p.Approved || p.Env["PORT"] != "3000" {
		t.Fatalf("profile = %+v, %v", p, err)
	}
	if err := s.ApproveStartup(ctx, p.ID); err != nil {
		t.Fatal(err)
	}
	if p, _ = s.Profile(ctx, p.ID); !p.Approved {
		t.Fatal("not approved")
	}
	// Same text: still approved; another text: approval lost.
	p.Name = "Front"
	if p, _ = s.SaveProfile(ctx, p); !p.Approved {
		t.Fatal("approval lost on rename")
	}
	p.Startup = "pnpm dev --open"
	if p, _ = s.SaveProfile(ctx, p); p.Approved {
		t.Fatal("changed startup still approved")
	}
	copyP, err := s.DuplicateProfile(ctx, p.ID, "Front (copy)")
	if err != nil || copyP.ID == p.ID || copyP.Approved {
		t.Fatalf("copy = %+v, %v", copyP, err)
	}
	if err := s.ReorderProfiles(ctx, []string{copyP.ID, p.ID}); err != nil {
		t.Fatal(err)
	}
	list, _ := s.Profiles(ctx, "")
	if len(list) != 2 || list[0].ID != copyP.ID {
		t.Fatalf("order = %+v", list)
	}

	root := t.TempDir()
	if err := os.Mkdir(filepath.Join(root, "web"), 0o750); err != nil {
		t.Fatal(err)
	}
	dir, err := ResolveDir(p, root)
	if err != nil || filepath.Base(dir) != "web" {
		t.Fatalf("dir = %s, %v", dir, err)
	}

	c, err := s.SaveCommand(ctx, Command{Name: "Dev", Command: "pnpm dev", Dir: "web", Button: true})
	if err != nil || c.Approved {
		t.Fatalf("command = %+v, %v", c, err)
	}
	if _, err := s.SaveCommand(ctx, Command{Name: "x", Command: "a", Dir: "../out"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("outside dir = %v", err)
	}
	if err := s.ApproveCommand(ctx, c.ID); err != nil {
		t.Fatal(err)
	}
	c.Command = "pnpm dev --host"
	if c, _ = s.SaveCommand(ctx, c); c.Approved {
		t.Fatal("changed command still approved")
	}
	if Fingerprint("a") == Fingerprint("b") || len(Fingerprint("a")) != 64 {
		t.Fatal("fingerprint")
	}

	if err := s.RecordRun(ctx, HistoryEntry{CommandID: c.ID, Name: "Dev", Command: c.Command, SessionID: "s1"}); err != nil {
		t.Fatal(err)
	}
	if err := s.RecordExit(ctx, "s1", 3); err != nil {
		t.Fatal(err)
	}
	hist, err := s.History(ctx, "", 10)
	if err != nil || len(hist) != 1 || hist[0].ExitCode == nil || *hist[0].ExitCode != 3 {
		t.Fatalf("history = %+v, %v", hist, err)
	}
	if c, _ = s.Command(ctx, c.ID); c.RunCount != 1 {
		t.Fatalf("runs = %d", c.RunCount)
	}

	id := core.NewID().String()
	if err := s.SaveLayout(ctx, `{"tabs":[]}`, []SavedSession{{ID: id, Title: "T", ShellID: "pwsh", Dir: root, Content: "hello"}}); err != nil {
		t.Fatal(err)
	}
	layout, sessions, err := s.Layout(ctx)
	if err != nil || layout != `{"tabs":[]}` || len(sessions) != 1 || sessions[0].Content != "hello" {
		t.Fatalf("layout = %s %+v %v", layout, sessions, err)
	}
	if err := s.SaveLayout(ctx, "not json", nil); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("bad layout = %v", err)
	}
}

func TestSuggestions(t *testing.T) {
	root := t.TempDir()
	write := func(rel, content string) {
		t.Helper()
		p := filepath.Join(root, rel)
		if err := os.MkdirAll(filepath.Dir(p), 0o750); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte(content), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	write("go.mod", "module x\n")
	write("Taskfile.yml", "version: '3'\ntasks:\n  build:\n    cmds: [go build]\n  _internal:\n    cmds: []\n  test:\n    cmds: []\nvars:\n  X: 1\n")
	write("Makefile", ".PHONY: all\nall: build\nbuild:\n\tgo build\nX := 1\n%.o: %.c\n")
	write("web/package.json", `{"scripts":{"dev":"vite","build":"vite build","bad; rm":"x"}}`)
	write("web/pnpm-lock.yaml", "")
	cmds := SuggestCommands(root)
	has := func(command, dir string) bool {
		return slices.ContainsFunc(cmds, func(s Suggestion) bool { return s.Command == command && s.Dir == dir })
	}
	for _, want := range [][2]string{{"go run .", ""}, {"go test ./...", ""}, {"task build", ""}, {"task test", ""}, {"make build", ""}, {"make all", ""}, {"pnpm run dev", "web"}} {
		if !has(want[0], want[1]) {
			t.Errorf("missing %v in %+v", want, cmds)
		}
	}
	for _, s := range cmds {
		if strings.Contains(s.Command, "rm") || strings.Contains(s.Command, "_internal") || strings.Contains(s.Command, "%") {
			t.Errorf("unexpected %+v", s)
		}
	}
	profiles := SuggestProfiles(root)
	if !slices.ContainsFunc(profiles, func(p Profile) bool { return p.Kind == "frontend" && p.DirValue == "web" }) ||
		!slices.ContainsFunc(profiles, func(p Profile) bool { return p.Kind == "backend" && p.DirMode == "project" }) {
		t.Fatalf("profiles = %+v", profiles)
	}
}

func TestOpenOptionsAndReplay(t *testing.T) {
	m, cmds, ptys := testManager(t,
		Shell{ID: "pwsh", Kind: ShellPwsh, Path: `C:\pwsh.exe`, Args: []string{"-NoLogo"}},
		Shell{ID: "cmd", Kind: ShellCmd, Path: `C:\cmd.exe`},
	)
	ctx := context.Background()
	dir := t.TempDir()
	s, err := m.Open(ctx, Options{ShellID: "pwsh", Dir: dir, Cols: 80, Rows: 24, Args: []string{"-NoProfile"}, Env: map[string]string{"PORT": "1"}, Title: "Web", ProjectID: "p"})
	if err != nil {
		t.Fatal(err)
	}
	c := (*cmds)[0]
	if !slices.Equal(c.Args, []string{"-NoLogo", "-NoProfile"}) || c.Env["PORT"] != "1" || c.Env["TERM"] != "xterm-256color" || s.Title() != "Web" || s.ProjectID != "p" {
		t.Fatalf("cmd = %+v, title %q", c, s.Title())
	}
	if _, err := m.Open(ctx, Options{ShellID: "pwsh", Dir: dir, Cols: 80, Rows: 24, Command: "go test ./..."}); err != nil {
		t.Fatal(err)
	}
	if args := (*cmds)[1].Args; !slices.Equal(args, []string{"-NoLogo", "-Command", "go test ./..."}) {
		t.Fatalf("run args = %v", args)
	}
	// cmd has no run mode: the command is typed.
	if _, err := m.Open(ctx, Options{ShellID: "cmd", Dir: dir, Cols: 80, Rows: 24, Command: "dir"}); err != nil {
		t.Fatal(err)
	}
	if in := (*ptys)[2].inputString(); in != "dir\r" {
		t.Fatalf("typed = %q", in)
	}

	// Output shown in a view is redrawn in the next one.
	first := newFakeConn()
	s.attach(first, false)
	(*ptys)[0].print("hello")
	waitUntil(t, "first output", func() bool { out, _ := first.output(); return out == "hello" })
	second := newFakeConn()
	s.attach(second, true)
	if out, _ := second.output(); out != "hello" {
		t.Fatalf("replay = %q", out)
	}
	(*ptys)[0].print(" world")
	waitUntil(t, "second output", func() bool { out, _ := second.output(); return out == "hello world" })

	// The limit comes from the settings.
	m.SetLimits(func() (int, int) { return 3, 0 })
	if _, err := m.Open(ctx, Options{ShellID: "pwsh", Dir: dir, Cols: 80, Rows: 24}); core.CodeOf(err) != core.CodeTerminalLimitReached {
		t.Fatalf("limit = %v", err)
	}
	_ = process.PTYCmd{}
}
