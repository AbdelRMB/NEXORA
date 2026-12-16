package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

// TerminalService opens terminals. It only starts the shells it detected
// (or the custom shell of the settings), in the user's home folder, with no
// argument coming from the frontend. Keyboard input and output go through
// the "terminal" stream (terminal.Manager.Serve).
type TerminalService struct {
	manager *terminal.Manager
	logger  *slog.Logger
}

// NewTerminalService returns a ready-to-bind TerminalService.
func NewTerminalService(manager *terminal.Manager, logger *slog.Logger) *TerminalService {
	return &TerminalService{manager: manager, logger: core.ModuleLogger(logger, "terminal")}
}

// Shells detects the shells installed on the computer, the default first.
func (s *TerminalService) Shells(ctx context.Context) ([]dto.TerminalShell, error) {
	return invoke(ctx, s.logger, "TerminalService.Shells", func(ctx context.Context) ([]dto.TerminalShell, error) {
		shells := s.manager.Shells(ctx)
		out := make([]dto.TerminalShell, 0, len(shells))
		for _, sh := range shells {
			out = append(out, dto.TerminalShell{
				ID: sh.ID, Kind: string(sh.Kind), Path: sh.Path, Version: sh.Version, Distro: sh.Distro,
				Default: sh.Default, ErrorCode: string(sh.ErrorCode),
			})
		}
		return out, nil
	})
}

func validSize(cols, rows int) error {
	if cols <= 0 || rows <= 0 || cols > process.MaxPTYSize || rows > process.MaxPTYSize {
		return core.E(core.CodeInvalidArgument, nil, "field", "size")
	}
	return nil
}

func toSession(sess *terminal.Session) dto.TerminalSession {
	return dto.TerminalSession{
		ID: sess.ID.String(), ShellID: sess.Shell.ID, ShellKind: string(sess.Shell.Kind), Dir: sess.Dir,
		CreatedAt: core.UnixMilli(sess.CreatedAt), Exited: sess.Exited(), ExitCode: sess.ExitCode(),
	}
}

// Start opens a terminal running the shell shellID, of cols × rows
// characters. The frontend then connects to the stream with its ID.
func (s *TerminalService) Start(ctx context.Context, shellID string, cols, rows int) (dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.Start", func(ctx context.Context) (dto.TerminalSession, error) {
		if shellID == "" || len(shellID) > 128 {
			return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "shellId")
		}
		if err := validSize(cols, rows); err != nil {
			return dto.TerminalSession{}, err
		}
		sess, err := s.manager.Start(ctx, shellID, cols, rows)
		if err != nil {
			return dto.TerminalSession{}, err
		}
		return toSession(sess), nil
	})
}

// Sessions lists the open terminals, oldest first (a reloaded page
// attaches to them again).
func (s *TerminalService) Sessions(ctx context.Context) ([]dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.Sessions", func(context.Context) ([]dto.TerminalSession, error) {
		list := s.manager.List()
		out := make([]dto.TerminalSession, 0, len(list))
		for _, sess := range list {
			out = append(out, toSession(sess))
		}
		return out, nil
	})
}

func (s *TerminalService) session(id string) (*terminal.Session, error) {
	parsed, err := core.ParseID(id)
	if err != nil {
		return nil, core.E(core.CodeInvalidArgument, err, "field", "id")
	}
	return s.manager.Get(parsed)
}

// Resize changes the size of a terminal.
func (s *TerminalService) Resize(ctx context.Context, id string, cols, rows int) error {
	return invokeErr(ctx, s.logger, "TerminalService.Resize", func(context.Context) error {
		if err := validSize(cols, rows); err != nil {
			return err
		}
		sess, err := s.session(id)
		if err != nil {
			return err
		}
		return sess.Resize(cols, rows)
	})
}

// Close kills a terminal, its shell and every program started from it.
func (s *TerminalService) Close(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "TerminalService.Close", func(context.Context) error {
		parsed, err := core.ParseID(id)
		if err != nil {
			return core.E(core.CodeInvalidArgument, err, "field", "id")
		}
		return s.manager.Close(parsed)
	})
}
