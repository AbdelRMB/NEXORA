package app

import (
	"context"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

func newTestTerminalService(t *testing.T) *TerminalService {
	t.Helper()
	m := terminal.NewManager(terminal.NewDetector(process.NewRunner(nil), nil), core.SystemClock{}, nil,
		func() terminal.CustomShell { return terminal.CustomShell{} })
	t.Cleanup(m.CloseAll)
	return NewTerminalService(m, nil)
}

func TestTerminalServiceValidatesInput(t *testing.T) {
	s := newTestTerminalService(t)
	ctx := context.Background()
	for name, call := range map[string]func() error{
		"empty shell": func() error { _, err := s.Start(ctx, "", 80, 24); return err },
		"long shell":  func() error { _, err := s.Start(ctx, strings.Repeat("x", 200), 80, 24); return err },
		"no columns":  func() error { _, err := s.Start(ctx, "cmd", 0, 24); return err },
		"huge size":   func() error { _, err := s.Start(ctx, "cmd", 80, process.MaxPTYSize+1); return err },
		"resize id":   func() error { return s.Resize(ctx, "../x", 80, 24) },
		"resize size": func() error { return s.Resize(ctx, core.NewID().String(), -1, 24) },
		"close id":    func() error { return s.Close(ctx, "") },
	} {
		if err := call(); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("%s: got %v, want INVALID_ARGUMENT", name, err)
		}
	}
	if _, err := s.Start(ctx, "unknown-shell", 80, 24); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown shell: %v", err)
	}
	if err := s.Close(ctx, core.NewID().String()); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown session: %v", err)
	}
	if list, err := s.Sessions(ctx); err != nil || len(list) != 0 {
		t.Errorf("sessions %v, %v", list, err)
	}
}
