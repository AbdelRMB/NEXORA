package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

// TerminalService opens terminals. It only starts the shells it detected
// (or the custom shell of the settings), in the user's home folder or in
// the folder of a known project, with no argument coming from the
// frontend. Keyboard input and output go through the "terminal" stream
// (terminal.Manager.Serve).
type TerminalService struct {
	manager  *terminal.Manager
	projects *projects.Repository
	logger   *slog.Logger
	// deps is nil in tests that only open shells.
	deps *terminalDeps
}

// NewTerminalService returns a ready-to-bind TerminalService.
func NewTerminalService(manager *terminal.Manager, repo *projects.Repository, logger *slog.Logger) *TerminalService {
	return &TerminalService{manager: manager, projects: repo, logger: core.ModuleLogger(logger, "terminal")}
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
		Title: sess.Title(), ProjectID: sess.ProjectID, ProfileID: sess.ProfileID, CommandID: sess.CommandID,
		RunsCommand: sess.RunsCommand,
	}
}

// Start opens a terminal running the shell shellID, of cols × rows
// characters, in the folder of the project projectID (or in the user's
// home folder when projectID is empty). The frontend then connects to the
// stream with its ID.
func (s *TerminalService) Start(ctx context.Context, shellID, projectID string, cols, rows int) (dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.Start", func(ctx context.Context) (dto.TerminalSession, error) {
		if shellID == "" || len(shellID) > 128 {
			return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "shellId")
		}
		if err := validSize(cols, rows); err != nil {
			return dto.TerminalSession{}, err
		}
		var dir string
		if projectID != "" {
			if len(projectID) > 128 {
				return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "projectId")
			}
			p, err := s.projects.Get(ctx, projectID)
			if err != nil {
				return dto.TerminalSession{}, err
			}
			dir = p.Path
		}
		sess, err := s.manager.Start(ctx, shellID, dir, cols, rows)
		if err == nil && projectID != "" {
			_ = s.projects.RecordActivity(ctx, projectID, projects.ActivityTerminal, map[string]string{"shell": string(sess.Shell.Kind)})
		}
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

// OpenPath opens a file path printed in the terminal id: in Visual Studio
// Code at line and column when it is installed, otherwise shown in the file
// explorer. Relative paths are resolved against the folder where the
// terminal started. The path must exist; nothing is run.
func (s *TerminalService) OpenPath(ctx context.Context, id, path string, line, column int) error {
	return invokeErr(ctx, s.logger, "TerminalService.OpenPath", func(ctx context.Context) error {
		if line < 0 || column < 0 || line > 1<<24 || column > 1<<24 {
			return core.E(core.CodeInvalidArgument, nil, "field", "line")
		}
		parsed, err := core.ParseID(id)
		if err != nil {
			return core.E(core.CodeInvalidArgument, err, "field", "id")
		}
		return s.manager.OpenPath(ctx, parsed, path, line, column)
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
