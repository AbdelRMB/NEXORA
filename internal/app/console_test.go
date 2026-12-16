package app

import (
	"bytes"
	"log/slog"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/secrets"
)

func TestConsoleHandler(t *testing.T) {
	var buf bytes.Buffer
	var level slog.LevelVar
	level.Set(slog.LevelInfo)
	logger := slog.New(newConsoleHandler(&buf, &level, true)).With(slog.String("module", "git"))

	logger.Debug("hidden")
	logger.Warn("status failed", slog.Int("count", 2), slog.Group("repo", slog.String("branch", "main")))
	logger.WithGroup("scan").Info("done")
	lines := strings.Split(strings.TrimSuffix(buf.String(), "\n"), "\n")
	if len(lines) != 2 {
		t.Fatalf("lines = %q", lines)
	}
	if !strings.Contains(lines[0], ansiYellow+"WRN"+ansiReset) || !strings.Contains(lines[0], "status failed") ||
		!strings.HasSuffix(lines[0], "module=git count=2 repo.branch=main") {
		t.Errorf("warning line = %q", lines[0])
	}
	if !strings.Contains(lines[1], ansiCyan+"INF"+ansiReset) || strings.Contains(lines[1], "msg=") ||
		strings.Contains(lines[1], "level=") {
		t.Errorf("info line = %q", lines[1])
	}

	level.Set(slog.LevelDebug)
	buf.Reset()
	plain := slog.New(newConsoleHandler(&buf, &level, false))
	plain.Debug("visible")
	if got := buf.String(); strings.Contains(got, "\x1b[") || !strings.Contains(got, " DBG visible") {
		t.Errorf("plain line = %q", got)
	}
}

func TestConsoleHandlerIsRedacted(t *testing.T) {
	var buf bytes.Buffer
	var level slog.LevelVar
	logger := slog.New(secrets.NewRedactingHandler(newConsoleHandler(&buf, &level, false)))
	logger.Info("push to https://user:hunter2@github.com/x", slog.String("token", "ghp_"+strings.Repeat("a", 36)))
	if out := buf.String(); strings.Contains(out, "hunter2") || strings.Contains(out, "ghp_aaa") {
		t.Errorf("secret written to the console: %q", out)
	}
}
