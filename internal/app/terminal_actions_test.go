package app

import (
	"context"
	"os"
	"path/filepath"
	"runtime"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/settings"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

// viewer is a frontend that displays a session (the output of a shell
// flows only while a view is attached).
type viewer struct {
	first []byte
	done  chan struct{}
}

func (v *viewer) Receive() ([]byte, error) {
	if v.first != nil {
		f := v.first
		v.first = nil
		return f, nil
	}
	<-v.done
	return nil, os.ErrClosed
}

func (v *viewer) Send([]byte) error { return nil }
func (v *viewer) Close() error      { return nil }

func watch(t *testing.T, m *terminal.Manager, id string) {
	t.Helper()
	v := &viewer{first: append([]byte{terminal.FrameOpen}, id...), done: make(chan struct{})}
	t.Cleanup(func() { close(v.done) })
	go m.Serve(v)
}

func TestTerminalCommandsNeedConsent(t *testing.T) {
	if runtime.GOOS != "windows" {
		t.Skip("Windows shells")
	}
	d := testdb.Open(t)
	clock := core.SystemClock{}
	bus := core.NewBus(clock)
	t.Cleanup(bus.Close)
	registry := settings.NewRegistry(d, bus, clock)
	if err := registry.Define(settings.TerminalDefinitions()...); err != nil {
		t.Fatal(err)
	}
	m := terminal.NewManager(terminal.NewDetector(process.NewRunner(nil), nil), clock, nil,
		func() terminal.CustomShell { return terminal.CustomShell{} })
	t.Cleanup(m.CloseAll)
	store := terminal.NewStore(d, clock)
	m.OnExit(func(s *terminal.Session, code int) {
		if s.RunsCommand {
			_ = store.RecordExit(context.Background(), s.ID.String(), code)
		}
	})
	s := NewTerminalService(m, projects.NewRepository(d, clock), nil)
	s.deps = &terminalDeps{store: store, settings: registry, bus: bus}
	ctx := context.Background()

	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "go.mod"), []byte("module x\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	disc := discovery.NewService(discovery.Config{
		DB: d, Bus: bus, Clock: clock, Logger: core.DiscardLogger(),
		Getenv: func(string) string { return "" }, Volumes: func() ([]platform.Volume, error) { return nil, nil },
	})
	projectID, err := disc.AddProject(ctx, dir)
	if err != nil {
		t.Fatal(err)
	}

	// Windows PowerShell runs the command as an argument: its exit code is
	// the one of the terminal.
	cmd, err := s.SaveCommand(ctx, dto.TerminalCommand{ProjectID: projectID, Name: "Fail", Command: "exit 3", ProfileID: ""})
	if err != nil {
		t.Fatal(err)
	}
	if err := registry.Set(ctx, map[string]any{settings.KeyTerminalDefaultShell: "powershell"}); err != nil {
		t.Fatal(err)
	}
	req := dto.TerminalRunRequest{CommandID: cmd.ID, ProjectID: projectID, Target: "new", Cols: 80, Rows: 24}
	if _, err := s.RunCommand(ctx, req); core.CodeOf(err) != core.CodeTerminalConsentRequired {
		t.Fatalf("without consent = %v", err)
	}
	m.SetDefaultShell(func() string { return "powershell" })
	req.Approve, req.Remember = true, true
	sess, err := s.RunCommand(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	if !sess.RunsCommand || sess.Title != "Fail" || sess.Dir != dir {
		t.Fatalf("session = %+v", sess)
	}
	watch(t, m, sess.ID)
	// Approved: runs again without asking.
	req.Approve, req.Remember = false, false
	again, err := s.RunCommand(ctx, req)
	if err != nil {
		t.Fatalf("approved command refused: %v", err)
	}
	watch(t, m, again.ID)
	deadline := time.Now().Add(20 * time.Second)
	var exit int64 = -1
	for time.Now().Before(deadline) && exit != 3 {
		hist, _ := s.History(ctx, projectID, 10)
		for _, h := range hist {
			if h.HasExitCode {
				exit = h.ExitCode
			}
		}
		time.Sleep(100 * time.Millisecond)
	}
	if exit != 3 {
		t.Fatalf("exit code = %d", exit)
	}

	// Suggestions are never run without an approval.
	suggestions, err := s.SuggestedCommands(ctx, projectID)
	if err != nil || len(suggestions) < 2 {
		t.Fatalf("suggestions = %+v, %v", suggestions, err)
	}
	sug := suggestions[0]
	if _, err := s.RunCommand(ctx, dto.TerminalRunRequest{Suggestion: &sug, ProjectID: projectID, Target: "new", Cols: 80, Rows: 24}); core.CodeOf(err) != core.CodeTerminalConsentRequired {
		t.Fatalf("suggestion without consent = %v", err)
	}

	// Profiles: a project profile opens in its subfolder.
	if err := os.Mkdir(filepath.Join(dir, "web"), 0o750); err != nil {
		t.Fatal(err)
	}
	p, err := s.SaveProfile(ctx, dto.TerminalProfile{ProjectID: projectID, Name: "Web", Kind: "frontend", DirMode: "relative", DirValue: "web", Startup: "echo hi"})
	if err != nil || p.Approved {
		t.Fatalf("profile = %+v, %v", p, err)
	}
	opened, err := s.Open(ctx, dto.TerminalOpenRequest{ProjectID: projectID, ProfileID: p.ID, Cols: 80, Rows: 24})
	if err != nil || filepath.Base(opened.Dir) != "web" || opened.Title != "Web" || opened.ProfileID != p.ID {
		t.Fatalf("opened = %+v, %v", opened, err)
	}
	if err := s.Rename(ctx, opened.ID, "Front"); err != nil {
		t.Fatal(err)
	}
	if list, _ := s.Sessions(ctx); len(list) == 0 {
		t.Fatal("no session")
	}

	// Layout to restore, then restored with a new shell.
	saved := dto.TerminalSavedSession{ID: opened.ID, Title: "Front", ShellID: opened.ShellID, ProfileID: p.ID, ProjectID: projectID, Dir: opened.Dir, Content: "old"}
	if err := s.SaveLayout(ctx, `{"tabs":[]}`, []dto.TerminalSavedSession{saved}); err != nil {
		t.Fatal(err)
	}
	layout, err := s.Layout(ctx)
	if err != nil || !layout.Restore || len(layout.Sessions) != 1 || layout.Sessions[0].Content != "old" {
		t.Fatalf("layout = %+v, %v", layout, err)
	}
	restored, err := s.Restore(ctx, layout.Sessions[0], 80, 24)
	if err != nil || restored.ID == opened.ID || filepath.Base(restored.Dir) != "web" {
		t.Fatalf("restored = %+v, %v", restored, err)
	}

	// Nothing busy: the window may close.
	if !s.allowClose(ctx) {
		t.Fatal("close refused with idle shells")
	}
}
