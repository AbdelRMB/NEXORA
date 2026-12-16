package app

import (
	"context"
	"fmt"
	"io"
	"log/slog"
	"sync"
)

// ANSI colours of the console handler.
const (
	ansiReset  = "\x1b[0m"
	ansiDim    = "\x1b[2m"
	ansiBold   = "\x1b[1m"
	ansiRed    = "\x1b[31m"
	ansiYellow = "\x1b[33m"
	ansiCyan   = "\x1b[36m"
	ansiGray   = "\x1b[90m"
)

// consoleHandler writes one readable line per record for the developer's
// terminal: time, coloured level and message, then the attributes in the
// text format of slog. Colours are left out when color is false (NO_COLOR).
type consoleHandler struct {
	mu    *sync.Mutex
	w     io.Writer
	color bool
	level slog.Leveler
	// attrs formats the attributes; time, level and message are written
	// by Handle.
	attrs slog.Handler
}

func newConsoleHandler(w io.Writer, level slog.Leveler, color bool) *consoleHandler {
	return &consoleHandler{
		mu: &sync.Mutex{}, w: w, color: color, level: level,
		attrs: slog.NewTextHandler(w, &slog.HandlerOptions{
			Level: slog.LevelDebug, // filtered by Enabled
			ReplaceAttr: func(groups []string, a slog.Attr) slog.Attr {
				if len(groups) == 0 && (a.Key == slog.TimeKey || a.Key == slog.LevelKey || a.Key == slog.MessageKey) {
					return slog.Attr{}
				}
				return a
			},
		}),
	}
}

func (h *consoleHandler) Enabled(_ context.Context, level slog.Level) bool {
	return level >= h.level.Level()
}

func levelLabel(level slog.Level) (string, string) {
	switch {
	case level >= slog.LevelError:
		return "ERR", ansiRed
	case level >= slog.LevelWarn:
		return "WRN", ansiYellow
	case level >= slog.LevelInfo:
		return "INF", ansiCyan
	default:
		return "DBG", ansiGray
	}
}

func (h *consoleHandler) paint(code, s string) string {
	if !h.color {
		return s
	}
	return code + s + ansiReset
}

func (h *consoleHandler) Handle(ctx context.Context, r slog.Record) error {
	label, color := levelLabel(r.Level)
	prefix := fmt.Sprintf("%s %s %s ",
		h.paint(ansiDim, r.Time.Format("15:04:05.000")), h.paint(color, label), h.paint(ansiBold, r.Message))
	h.mu.Lock()
	defer h.mu.Unlock()
	if _, err := io.WriteString(h.w, prefix); err != nil {
		return err
	}
	// The text handler ends the line, even without attributes.
	return h.attrs.Handle(ctx, r)
}

func (h *consoleHandler) WithAttrs(attrs []slog.Attr) slog.Handler {
	clone := *h
	clone.attrs = h.attrs.WithAttrs(attrs)
	return &clone
}

func (h *consoleHandler) WithGroup(name string) slog.Handler {
	clone := *h
	clone.attrs = h.attrs.WithGroup(name)
	return &clone
}
