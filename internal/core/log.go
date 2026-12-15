package core

import (
	"context"
	"io"
	"log/slog"
)

// Logger attributes shared by every package.
const (
	LogModule      = "module"
	LogCorrelation = "correlation"
)

// ModuleLogger returns logger annotated with the module name. Packages
// receive their logger by injection and call this once.
func ModuleLogger(logger *slog.Logger, module string) *slog.Logger {
	if logger == nil {
		logger = DiscardLogger()
	}
	return logger.With(slog.String(LogModule, module))
}

// DiscardLogger returns a logger that writes nothing (tests, defaults).
func DiscardLogger() *slog.Logger {
	return slog.New(slog.NewTextHandler(io.Discard, nil))
}

type correlationKey struct{}

// WithCorrelation stores a correlation identifier in ctx. Events and logs
// emitted while handling one request share it.
func WithCorrelation(ctx context.Context, id string) context.Context {
	return context.WithValue(ctx, correlationKey{}, id)
}

// CorrelationOf returns the correlation identifier of ctx, if any.
func CorrelationOf(ctx context.Context) string {
	id, _ := ctx.Value(correlationKey{}).(string)
	return id
}
