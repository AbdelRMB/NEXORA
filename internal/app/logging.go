package app

import (
	"context"
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"gopkg.in/natefinch/lumberjack.v2"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
)

// EnvLogLevel overrides the "advanced.logLevel" setting when set.
const EnvLogLevel = "NEXORA_LOG_LEVEL"

// Log file limits: rotated every day or at 20 MB, kept 14 days.
const (
	logMaxSizeMB = 20
	logMaxAge    = 14
)

// Logging is the application logger: JSON lines in a rotating file, plus
// readable, coloured text on stderr in development. Every record goes
// through the secret redaction handler.
type Logging struct {
	Logger *slog.Logger
	level  slog.LevelVar
	pinned bool // level forced by the environment
	file   *lumberjack.Logger
	stop   chan struct{}
	once   sync.Once
}

// NewLogging opens the log file in dir. getenv is injected for tests.
func NewLogging(dir string, dev bool, clock core.Clock, getenv func(string) string) *Logging {
	l := &Logging{
		file: &lumberjack.Logger{
			Filename:  filepath.Join(dir, "nexora.log"),
			MaxSize:   logMaxSizeMB,
			MaxAge:    logMaxAge,
			LocalTime: true,
		},
		stop: make(chan struct{}),
	}
	l.level.Set(slog.LevelInfo)
	if dev {
		l.level.Set(slog.LevelDebug)
	}
	if v := getenv(EnvLogLevel); v != "" {
		if level, ok := ParseLevel(v); ok {
			l.level.Set(level)
			l.pinned = true
		}
	}

	opts := &slog.HandlerOptions{Level: &l.level}
	var handler slog.Handler = slog.NewJSONHandler(l.file, opts)
	if dev {
		// Readable, coloured lines in the terminal (NO_COLOR turns colours off).
		console := newConsoleHandler(os.Stderr, &l.level, getenv("NO_COLOR") == "")
		handler = slog.NewMultiHandler(handler, console)
	}
	l.Logger = slog.New(secrets.NewRedactingHandler(handler))
	go l.rotateDaily(clock)
	return l
}

// ParseLevel parses debug, info, warn or error.
func ParseLevel(s string) (slog.Level, bool) {
	switch strings.ToLower(strings.TrimSpace(s)) {
	case "debug":
		return slog.LevelDebug, true
	case "info":
		return slog.LevelInfo, true
	case "warn", "warning":
		return slog.LevelWarn, true
	case "error":
		return slog.LevelError, true
	}
	return 0, false
}

// SetLevel changes the level at runtime, unless the environment forces it.
func (l *Logging) SetLevel(s string) {
	if level, ok := ParseLevel(s); ok && !l.pinned {
		l.level.Set(level)
	}
}

// Level returns the current level.
func (l *Logging) Level() slog.Level { return l.level.Level() }

func (l *Logging) rotateDaily(clock core.Clock) {
	for {
		now := clock.Now()
		next := time.Date(now.Year(), now.Month(), now.Day()+1, 0, 0, 0, 0, now.Location())
		timer := time.NewTimer(next.Sub(now))
		select {
		case <-timer.C:
			_ = l.file.Rotate()
		case <-l.stop:
			timer.Stop()
			return
		}
	}
}

// QuietLogger returns a logger for a verbose library: only warnings and
// errors are kept, unless the level is debug.
func (l *Logging) QuietLogger(module string) *slog.Logger {
	return slog.New(&quietHandler{next: l.Logger.Handler(), level: &l.level}).With(slog.String(core.LogModule, module))
}

type quietHandler struct {
	next  slog.Handler
	level *slog.LevelVar
}

func (h *quietHandler) Enabled(ctx context.Context, level slog.Level) bool {
	if level < slog.LevelWarn && h.level.Level() > slog.LevelDebug {
		return false
	}
	return h.next.Enabled(ctx, level)
}

func (h *quietHandler) Handle(ctx context.Context, r slog.Record) error { return h.next.Handle(ctx, r) }

func (h *quietHandler) WithAttrs(attrs []slog.Attr) slog.Handler {
	return &quietHandler{next: h.next.WithAttrs(attrs), level: h.level}
}

func (h *quietHandler) WithGroup(name string) slog.Handler {
	return &quietHandler{next: h.next.WithGroup(name), level: h.level}
}

// Writer returns the log file, for libraries that need an io.Writer.
func (l *Logging) Writer() io.Writer { return l.file }

// Close flushes and closes the log file.
func (l *Logging) Close() error {
	l.once.Do(func() { close(l.stop) })
	return l.file.Close()
}
