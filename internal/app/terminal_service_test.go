package app

import (
	"context"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

func newTestTerminalService(t *testing.T) *TerminalService {
	t.Helper()
	m := terminal.NewManager(terminal.NewDetector(process.NewRunner(nil), nil), core.SystemClock{}, nil,
		func() terminal.CustomShell { return terminal.CustomShell{} })
	t.Cleanup(m.CloseAll)
	return NewTerminalService(m, projects.NewRepository(testdb.Open(t), core.SystemClock{}), nil)
}

func TestTerminalServiceValidatesInput(t *testing.T) {
	s := newTestTerminalService(t)
	ctx := context.Background()
	for name, call := range map[string]func() error{
		"empty shell":  func() error { _, err := s.Start(ctx, "", "", 80, 24); return err },
		"long shell":   func() error { _, err := s.Start(ctx, strings.Repeat("x", 200), "", 80, 24); return err },
		"no columns":   func() error { _, err := s.Start(ctx, "cmd", "", 0, 24); return err },
		"huge size":    func() error { _, err := s.Start(ctx, "cmd", "", 80, process.MaxPTYSize+1); return err },
		"resize id":    func() error { return s.Resize(ctx, "../x", 80, 24) },
		"resize size":  func() error { return s.Resize(ctx, core.NewID().String(), -1, 24) },
		"close id":     func() error { return s.Close(ctx, "") },
		"long project": func() error { _, err := s.Start(ctx, "cmd", strings.Repeat("p", 200), 80, 24); return err },
		"open id":      func() error { return s.OpenPath(ctx, "x", "a.txt", 0, 0) },
		"open line":    func() error { return s.OpenPath(ctx, core.NewID().String(), "a.txt", -1, 0) },
	} {
		if err := call(); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("%s: got %v, want INVALID_ARGUMENT", name, err)
		}
	}
	if _, err := s.Start(ctx, "unknown-shell", "", 80, 24); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown shell: %v", err)
	}
	if _, err := s.Start(ctx, "cmd", "unknown-project", 80, 24); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown project: %v", err)
	}
	if err := s.Close(ctx, core.NewID().String()); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown session: %v", err)
	}
	if list, err := s.Sessions(ctx); err != nil || len(list) != 0 {
		t.Errorf("sessions %v, %v", list, err)
	}
}
