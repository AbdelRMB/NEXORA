package app

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"runtime/debug"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// MarshalError serialises an error returned by a bound method. Only the code,
// the params and the retry hint reach the frontend: an untyped error becomes
// INTERNAL and its message stays in the logs.
func MarshalError(err error) []byte {
	data, jerr := json.Marshal(core.AsAppError(err))
	if jerr != nil {
		return []byte(`{"code":"INTERNAL","params":{},"retryable":false}`)
	}
	return data
}

// invoke wraps every bound method: it logs the call (name, duration, result
// code, never the arguments), turns a panic into INTERNAL and normalises
// the error.
func invoke[T any](ctx context.Context, logger *slog.Logger, name string, fn func(context.Context) (T, error)) (result T, err error) {
	start := time.Now()
	defer func() {
		if p := recover(); p != nil {
			logger.Error("bound method panicked", slog.String("method", name),
				slog.Any("panic", p), slog.String("stack", string(debug.Stack())))
			err = core.E(core.CodeInternal, fmt.Errorf("panic: %v", p))
		}
		if err != nil {
			appErr := core.AsAppError(err)
			level := slog.LevelWarn
			if appErr.Code == core.CodeInternal {
				level = slog.LevelError
			}
			logger.Log(ctx, level, "call failed", slog.String("method", name),
				slog.Duration("duration", time.Since(start)), slog.Any("error", appErr))
			err = appErr
			return
		}
		logger.Debug("call", slog.String("method", name), slog.Duration("duration", time.Since(start)))
	}()
	return fn(ctx)
}

// invokeErr is invoke for methods without a result.
func invokeErr(ctx context.Context, logger *slog.Logger, name string, fn func(context.Context) error) error {
	_, err := invoke(ctx, logger, name, func(ctx context.Context) (struct{}, error) {
		return struct{}{}, fn(ctx)
	})
	return err
}
