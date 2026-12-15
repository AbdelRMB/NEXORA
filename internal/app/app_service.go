package app

import (
	"context"
	"log/slog"
	"runtime"
	"unicode/utf8"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// maxFrontendLog bounds a message reported by the frontend.
const maxFrontendLog = 4096

// AppService exposes general information about the application to the
// frontend and receives its error reports.
//
//nolint:revive // the name is what the frontend sees in the generated bindings
type AppService struct {
	paths    platform.Paths
	logger   *slog.Logger
	frontend *slog.Logger
}

// NewAppService returns a ready-to-bind AppService.
func NewAppService(paths platform.Paths, logger *slog.Logger) *AppService {
	return &AppService{
		paths:    paths,
		logger:   core.ModuleLogger(logger, "app"),
		frontend: core.ModuleLogger(logger, "frontend"),
	}
}

// Info returns the version, platform and data directories of the running
// application.
func (s *AppService) Info() dto.AppInfo {
	return dto.AppInfo{
		Version:   core.Version,
		Commit:    core.Commit,
		OS:        runtime.GOOS,
		Arch:      runtime.GOARCH,
		GoVersion: runtime.Version(),
		Paths: dto.AppPaths{
			Data:  s.paths.Data,
			Logs:  s.paths.Logs,
			Cache: s.paths.Cache,
		},
	}
}

// LogFrontend writes an error or warning reported by the frontend (render
// error, unhandled rejection) to the application log. level is "error",
// "warn" or "info"; message is truncated and goes through secret redaction.
func (s *AppService) LogFrontend(ctx context.Context, level, message string) error {
	return invokeErr(ctx, s.logger, "AppService.LogFrontend", func(ctx context.Context) error {
		var lvl slog.Level
		switch level {
		case "error":
			lvl = slog.LevelError
		case "warn":
			lvl = slog.LevelWarn
		case "info":
			lvl = slog.LevelInfo
		default:
			return core.E(core.CodeInvalidArgument, nil, "field", "level")
		}
		if len(message) > maxFrontendLog {
			message = message[:maxFrontendLog]
			for !utf8.ValidString(message) {
				message = message[:len(message)-1]
			}
			message += "…"
		}
		s.frontend.Log(ctx, lvl, message)
		return nil
	})
}
