package app

import (
	"context"
	"log/slog"
	"strings"
	"sync/atomic"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/settings"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

// EventTerminalCloseRequested is published when the window is closed while
// programs run in terminals: the interface asks for a confirmation.
// Payload: TerminalCloseRequested.
const EventTerminalCloseRequested core.EventName = "terminal.closeRequested"

// TerminalCloseRequested is the payload of EventTerminalCloseRequested.
type TerminalCloseRequested struct {
	Busy int `json:"busy"`
}

// terminalDeps are the collaborators of the profiles, commands and
// restoration, set by NewRuntime.
type terminalDeps struct {
	store    *terminal.Store
	settings *settings.Registry
	bus      *core.Bus
	// quit closes the application once the user confirmed it.
	quit      func()
	confirmed atomic.Bool
}

func (s *TerminalService) needStore() (*terminalDeps, error) {
	if s.deps == nil || s.deps.store == nil {
		return nil, core.E(core.CodeInternal, nil)
	}
	return s.deps, nil
}

// allowClose tells whether the window may close: not while programs run
// in terminals, until the user confirmed (ConfirmClose).
func (s *TerminalService) allowClose(ctx context.Context) bool {
	if s.deps == nil || s.deps.confirmed.Load() {
		return true
	}
	busy := s.manager.Busy()
	if busy == 0 {
		return true
	}
	s.deps.bus.Publish(ctx, EventTerminalCloseRequested, TerminalCloseRequested{Busy: busy})
	return false
}

// ConfirmClose closes the application although programs run in
// terminals: the user confirmed it.
func (s *TerminalService) ConfirmClose(ctx context.Context) error {
	return invokeErr(ctx, s.logger, "TerminalService.ConfirmClose", func(context.Context) error {
		if s.deps == nil || s.deps.quit == nil {
			return nil
		}
		s.deps.confirmed.Store(true)
		go s.deps.quit()
		return nil
	})
}

// projectDir returns the folder of a project, or "" without one.
func (s *TerminalService) projectDir(ctx context.Context, projectID string) (string, error) {
	if projectID == "" {
		return "", nil
	}
	if _, err := core.ParseID(projectID); err != nil {
		return "", err
	}
	p, err := s.projects.Get(ctx, projectID)
	if err != nil {
		return "", err
	}
	return p.Path, nil
}

// Open opens a terminal with a profile, or with a shell, in a project (or
// the home folder). The startup command of the profile runs only when the
// user approved it as it is.
func (s *TerminalService) Open(ctx context.Context, req dto.TerminalOpenRequest) (dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.Open", func(ctx context.Context) (dto.TerminalSession, error) {
		if err := validSize(req.Cols, req.Rows); err != nil {
			return dto.TerminalSession{}, err
		}
		if len(req.Title) > 80 || strings.ContainsAny(req.Title, "\r\n\x00") || len(req.ShellID) > 128 {
			return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "title")
		}
		dir, err := s.projectDir(ctx, req.ProjectID)
		if err != nil {
			return dto.TerminalSession{}, err
		}
		o := terminal.Options{ShellID: req.ShellID, Dir: dir, Cols: req.Cols, Rows: req.Rows, Title: req.Title, ProjectID: req.ProjectID}
		if req.ProfileID != "" {
			if err := s.applyProfile(ctx, req.ProfileID, req.ProjectID, dir, &o, true); err != nil {
				return dto.TerminalSession{}, err
			}
		}
		if o.ShellID == "" {
			o.ShellID = s.defaultShell(ctx)
		}
		sess, err := s.manager.Open(ctx, o)
		if err != nil {
			return dto.TerminalSession{}, err
		}
		if req.ProjectID != "" {
			_ = s.projects.RecordActivity(ctx, req.ProjectID, projects.ActivityTerminal, map[string]string{"shell": string(sess.Shell.Kind)})
		}
		return toSession(sess), nil
	})
}

// applyProfile fills the options from a profile of the project (or a
// global one).
func (s *TerminalService) applyProfile(ctx context.Context, profileID, projectID, projectDir string, o *terminal.Options, startup bool) error {
	d, err := s.needStore()
	if err != nil {
		return err
	}
	p, err := d.store.Profile(ctx, profileID)
	if err != nil {
		return err
	}
	if p.ProjectID != "" && p.ProjectID != projectID {
		return core.E(core.CodeInvalidArgument, nil, "field", "profileId")
	}
	dir, err := terminal.ResolveDir(p, projectDir)
	if err != nil {
		return err
	}
	args, err := terminal.ProfileArgs(p)
	if err != nil {
		return core.E(core.CodeInvalidArgument, err, "field", "args")
	}
	o.Dir, o.Args, o.Env, o.ProfileID = dir, args, p.Env, p.ID
	if p.ShellID != "" && o.ShellID == "" {
		o.ShellID = p.ShellID
	}
	if o.Title == "" {
		o.Title = p.Name
	}
	if startup && p.Approved {
		o.Startup = p.Startup
	}
	return nil
}

// defaultShell returns the default shell detected (or chosen).
func (s *TerminalService) defaultShell(ctx context.Context) string {
	shells := s.manager.Shells(ctx)
	for _, sh := range shells {
		if sh.Default && sh.ErrorCode == "" {
			return sh.ID
		}
	}
	for _, sh := range shells {
		if sh.ErrorCode == "" {
			return sh.ID
		}
	}
	return ""
}

// Rename changes the title of a terminal.
func (s *TerminalService) Rename(ctx context.Context, id, title string) error {
	return invokeErr(ctx, s.logger, "TerminalService.Rename", func(context.Context) error {
		title = strings.TrimSpace(title)
		if len(title) > 80 || strings.ContainsAny(title, "\r\n\x00") {
			return core.E(core.CodeInvalidArgument, nil, "field", "title")
		}
		sess, err := s.session(id)
		if err != nil {
			return err
		}
		sess.SetTitle(title)
		return nil
	})
}

// Activity tells, for every terminal, whether a program runs in it.
func (s *TerminalService) Activity(ctx context.Context) ([]dto.TerminalActivity, error) {
	return invoke(ctx, s.logger, "TerminalService.Activity", func(context.Context) ([]dto.TerminalActivity, error) {
		list := s.manager.List()
		out := make([]dto.TerminalActivity, 0, len(list))
		for _, sess := range list {
			busy, program := sess.Activity()
			out = append(out, dto.TerminalActivity{ID: sess.ID.String(), Busy: busy, Program: program})
		}
		return out, nil
	})
}

func toProfileDTO(p terminal.Profile) dto.TerminalProfile {
	return dto.TerminalProfile{
		ID: p.ID, ProjectID: p.ProjectID, Name: p.Name, Kind: p.Kind, ShellID: p.ShellID, Args: p.Args, DirMode: p.DirMode,
		DirValue: p.DirValue, Env: p.Env, Startup: p.Startup, Approved: p.Approved, Icon: p.Icon, Color: p.Color,
	}
}

func fromProfileDTO(p dto.TerminalProfile) terminal.Profile {
	env := p.Env
	if env == nil {
		env = map[string]string{}
	}
	return terminal.Profile{
		ID: p.ID, ProjectID: p.ProjectID, Name: p.Name, Kind: p.Kind, ShellID: p.ShellID, Args: p.Args, DirMode: p.DirMode,
		DirValue: p.DirValue, Env: env, Startup: p.Startup, Icon: p.Icon, Color: p.Color,
	}
}

func checkOptionalID(id string) error {
	if id == "" {
		return nil
	}
	_, err := core.ParseID(id)
	return err
}

// Profiles lists the global profiles and those of a project.
func (s *TerminalService) Profiles(ctx context.Context, projectID string) ([]dto.TerminalProfile, error) {
	return invoke(ctx, s.logger, "TerminalService.Profiles", func(ctx context.Context) ([]dto.TerminalProfile, error) {
		d, err := s.needStore()
		if err != nil {
			return nil, err
		}
		if err := checkOptionalID(projectID); err != nil {
			return nil, err
		}
		list, err := d.store.Profiles(ctx, projectID)
		if err != nil {
			return nil, err
		}
		out := make([]dto.TerminalProfile, 0, len(list))
		for _, p := range list {
			out = append(out, toProfileDTO(p))
		}
		return out, nil
	})
}

// SaveProfile creates (empty ID) or updates a profile.
func (s *TerminalService) SaveProfile(ctx context.Context, p dto.TerminalProfile) (dto.TerminalProfile, error) {
	return invoke(ctx, s.logger, "TerminalService.SaveProfile", func(ctx context.Context) (dto.TerminalProfile, error) {
		d, err := s.needStore()
		if err != nil {
			return dto.TerminalProfile{}, err
		}
		if err := checkOptionalID(p.ProjectID); err != nil {
			return dto.TerminalProfile{}, err
		}
		saved, err := d.store.SaveProfile(ctx, fromProfileDTO(p))
		if err != nil {
			return dto.TerminalProfile{}, err
		}
		return toProfileDTO(saved), nil
	})
}

// DuplicateProfile copies a profile (without its approval).
func (s *TerminalService) DuplicateProfile(ctx context.Context, id, name string) (dto.TerminalProfile, error) {
	return invoke(ctx, s.logger, "TerminalService.DuplicateProfile", func(ctx context.Context) (dto.TerminalProfile, error) {
		d, err := s.needStore()
		if err != nil {
			return dto.TerminalProfile{}, err
		}
		p, err := d.store.DuplicateProfile(ctx, id, name)
		if err != nil {
			return dto.TerminalProfile{}, err
		}
		return toProfileDTO(p), nil
	})
}

// DeleteProfile removes a profile.
func (s *TerminalService) DeleteProfile(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "TerminalService.DeleteProfile", func(ctx context.Context) error {
		d, err := s.needStore()
		if err != nil {
			return err
		}
		return d.store.DeleteProfile(ctx, id)
	})
}

// ReorderProfiles saves the order of profiles.
func (s *TerminalService) ReorderProfiles(ctx context.Context, ids []string) error {
	return invokeErr(ctx, s.logger, "TerminalService.ReorderProfiles", func(ctx context.Context) error {
		d, err := s.needStore()
		if err != nil {
			return err
		}
		return d.store.ReorderProfiles(ctx, ids)
	})
}

// ApproveStartup records that the user approved the startup command of a
// profile, as it is now.
func (s *TerminalService) ApproveStartup(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "TerminalService.ApproveStartup", func(ctx context.Context) error {
		d, err := s.needStore()
		if err != nil {
			return err
		}
		return d.store.ApproveStartup(ctx, id)
	})
}

// SuggestedProfiles proposes profiles from the technologies of a project.
// Nothing is created: the user accepts them one by one.
func (s *TerminalService) SuggestedProfiles(ctx context.Context, projectID string) ([]dto.TerminalProfile, error) {
	return invoke(ctx, s.logger, "TerminalService.SuggestedProfiles", func(ctx context.Context) ([]dto.TerminalProfile, error) {
		dir, err := s.projectDir(ctx, projectID)
		if err != nil || dir == "" {
			return []dto.TerminalProfile{}, err
		}
		list := terminal.SuggestProfiles(dir)
		out := make([]dto.TerminalProfile, 0, len(list))
		for _, p := range list {
			p.ProjectID = projectID
			out = append(out, toProfileDTO(p))
		}
		return out, nil
	})
}

func toCommandDTO(c terminal.Command) dto.TerminalCommand {
	return dto.TerminalCommand{
		ID: c.ID, ProjectID: c.ProjectID, Name: c.Name, Command: c.Command, Dir: c.Dir, ProfileID: c.ProfileID,
		Favorite: c.Favorite, Button: c.Button, Approved: c.Approved, RunCount: c.RunCount, LastRunAt: c.LastRunAt,
	}
}

// Commands lists the global saved commands and those of a project.
func (s *TerminalService) Commands(ctx context.Context, projectID string) ([]dto.TerminalCommand, error) {
	return invoke(ctx, s.logger, "TerminalService.Commands", func(ctx context.Context) ([]dto.TerminalCommand, error) {
		d, err := s.needStore()
		if err != nil {
			return nil, err
		}
		if err := checkOptionalID(projectID); err != nil {
			return nil, err
		}
		list, err := d.store.Commands(ctx, projectID)
		if err != nil {
			return nil, err
		}
		out := make([]dto.TerminalCommand, 0, len(list))
		for _, c := range list {
			out = append(out, toCommandDTO(c))
		}
		return out, nil
	})
}

// SaveCommand creates (empty ID) or updates a saved command. Its approval
// is kept only when the text did not change.
func (s *TerminalService) SaveCommand(ctx context.Context, c dto.TerminalCommand) (dto.TerminalCommand, error) {
	return invoke(ctx, s.logger, "TerminalService.SaveCommand", func(ctx context.Context) (dto.TerminalCommand, error) {
		d, err := s.needStore()
		if err != nil {
			return dto.TerminalCommand{}, err
		}
		if err := checkOptionalID(c.ProjectID); err != nil {
			return dto.TerminalCommand{}, err
		}
		saved, err := d.store.SaveCommand(ctx, terminal.Command{
			ID: c.ID, ProjectID: c.ProjectID, Name: c.Name, Command: c.Command, Dir: c.Dir, ProfileID: c.ProfileID,
			Favorite: c.Favorite, Button: c.Button,
		})
		if err != nil {
			return dto.TerminalCommand{}, err
		}
		return toCommandDTO(saved), nil
	})
}

// DeleteCommand removes a saved command.
func (s *TerminalService) DeleteCommand(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "TerminalService.DeleteCommand", func(ctx context.Context) error {
		d, err := s.needStore()
		if err != nil {
			return err
		}
		return d.store.DeleteCommand(ctx, id)
	})
}

// SuggestedCommands proposes commands from the manifests of a project.
// They never run without a click and an approval.
func (s *TerminalService) SuggestedCommands(ctx context.Context, projectID string) ([]dto.TerminalSuggestion, error) {
	return invoke(ctx, s.logger, "TerminalService.SuggestedCommands", func(ctx context.Context) ([]dto.TerminalSuggestion, error) {
		dir, err := s.projectDir(ctx, projectID)
		if err != nil || dir == "" {
			return []dto.TerminalSuggestion{}, err
		}
		list := terminal.SuggestCommands(dir)
		out := make([]dto.TerminalSuggestion, 0, len(list))
		for _, c := range list {
			out = append(out, dto.TerminalSuggestion{Name: c.Name, Command: c.Command, Dir: c.Dir, Source: c.Source})
		}
		return out, nil
	})
}

// RunCommand runs a saved command or a suggestion, in a new terminal named
// after it (the exit code is recorded when the shell can report it) or
// typed in the active terminal. A command runs only when the user approved
// it: now (approve) or earlier for the same text (saved commands).
func (s *TerminalService) RunCommand(ctx context.Context, req dto.TerminalRunRequest) (dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.RunCommand", func(ctx context.Context) (dto.TerminalSession, error) {
		d, err := s.needStore()
		if err != nil {
			return dto.TerminalSession{}, err
		}
		var cmd terminal.Command
		switch {
		case req.CommandID != "":
			if cmd, err = d.store.Command(ctx, req.CommandID); err != nil {
				return dto.TerminalSession{}, err
			}
			if cmd.ProjectID != "" && cmd.ProjectID != req.ProjectID {
				return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "projectId")
			}
			if !cmd.Approved && !req.Approve {
				return dto.TerminalSession{}, core.E(core.CodeTerminalConsentRequired, nil)
			}
			if req.Approve && req.Remember {
				if err := d.store.ApproveCommand(ctx, cmd.ID); err != nil {
					return dto.TerminalSession{}, err
				}
			}
		case req.Suggestion != nil:
			// Suggestions are never remembered: each run is approved.
			if !req.Approve {
				return dto.TerminalSession{}, core.E(core.CodeTerminalConsentRequired, nil)
			}
			cmd = terminal.Command{Name: req.Suggestion.Name, Command: req.Suggestion.Command, Dir: req.Suggestion.Dir}
			if strings.TrimSpace(cmd.Command) == "" || len(cmd.Command) > 4096 || strings.ContainsAny(cmd.Command, "\r\n\x00") {
				return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "command")
			}
		default:
			return dto.TerminalSession{}, core.E(core.CodeInvalidArgument, nil, "field", "command")
		}
		var sess *terminal.Session
		if req.Target == "active" {
			if sess, err = s.session(req.SessionID); err != nil {
				return dto.TerminalSession{}, err
			}
			if err := sess.Write([]byte(cmd.Command + "\r")); err != nil {
				return dto.TerminalSession{}, err
			}
		} else {
			if sess, err = s.openForCommand(ctx, req, cmd); err != nil {
				return dto.TerminalSession{}, err
			}
		}
		if err := d.store.RecordRun(ctx, terminal.HistoryEntry{
			CommandID: cmd.ID, ProjectID: req.ProjectID, Name: cmd.Name, Command: cmd.Command, SessionID: sess.ID.String(),
		}); err != nil {
			s.logger.Debug("run not recorded", slog.Any("error", err))
		}
		return toSession(sess), nil
	})
}

// openForCommand opens the terminal of a command: its profile, the project
// folder (or its subfolder).
func (s *TerminalService) openForCommand(ctx context.Context, req dto.TerminalRunRequest, cmd terminal.Command) (*terminal.Session, error) {
	if err := validSize(req.Cols, req.Rows); err != nil {
		return nil, err
	}
	projectDir, err := s.projectDir(ctx, req.ProjectID)
	if err != nil {
		return nil, err
	}
	o := terminal.Options{Dir: projectDir, Cols: req.Cols, Rows: req.Rows, Title: cmd.Name, ProjectID: req.ProjectID, CommandID: cmd.ID, Command: cmd.Command}
	if cmd.ProfileID != "" {
		if err := s.applyProfile(ctx, cmd.ProfileID, req.ProjectID, projectDir, &o, false); err != nil {
			return nil, err
		}
		o.Title, o.Args = cmd.Name, nil
	}
	if cmd.Dir != "" {
		if projectDir == "" {
			return nil, core.E(core.CodeInvalidArgument, nil, "field", "dir")
		}
		guard, err := pathguard.New(projectDir)
		if err != nil {
			return nil, err
		}
		if o.Dir, err = guard.Join(projectDir, cmd.Dir); err != nil {
			return nil, err
		}
	}
	if o.ShellID == "" {
		o.ShellID = s.defaultShell(ctx)
	}
	return s.manager.Open(ctx, o)
}

// History lists the latest commands run by the application, of a project
// ("" : every project).
func (s *TerminalService) History(ctx context.Context, projectID string, limit int) ([]dto.TerminalHistoryEntry, error) {
	return invoke(ctx, s.logger, "TerminalService.History", func(ctx context.Context) ([]dto.TerminalHistoryEntry, error) {
		d, err := s.needStore()
		if err != nil {
			return nil, err
		}
		if err := checkOptionalID(projectID); err != nil {
			return nil, err
		}
		list, err := d.store.History(ctx, projectID, limit)
		if err != nil {
			return nil, err
		}
		out := make([]dto.TerminalHistoryEntry, 0, len(list))
		for _, e := range list {
			x := dto.TerminalHistoryEntry{ID: e.ID, CommandID: e.CommandID, ProjectID: e.ProjectID, Name: e.Name, Command: e.Command, RanAt: e.RanAt}
			if e.ExitCode != nil {
				x.HasExitCode, x.ExitCode = true, *e.ExitCode
			}
			out = append(out, x)
		}
		return out, nil
	})
}

// SaveLayout keeps the tabs and splits of the terminals and what restores
// them (shell, profile, folder, and the screen when asked).
func (s *TerminalService) SaveLayout(ctx context.Context, layout string, sessions []dto.TerminalSavedSession) error {
	return invokeErr(ctx, s.logger, "TerminalService.SaveLayout", func(ctx context.Context) error {
		d, err := s.needStore()
		if err != nil {
			return err
		}
		keepContent := settings.Get[bool](d.settings, settings.KeyTerminalRestoreContent)
		list := make([]terminal.SavedSession, 0, len(sessions))
		for _, x := range sessions {
			content := x.Content
			if !keepContent {
				content = ""
			}
			list = append(list, terminal.SavedSession{
				ID: x.ID, Title: x.Title, ShellID: x.ShellID, ProfileID: x.ProfileID, ProjectID: x.ProjectID, Dir: x.Dir,
				Exited: x.Exited, Content: content,
			})
		}
		return d.store.SaveLayout(ctx, layout, list)
	})
}

// Layout reads the terminals to restore.
func (s *TerminalService) Layout(ctx context.Context) (dto.TerminalLayout, error) {
	return invoke(ctx, s.logger, "TerminalService.Layout", func(ctx context.Context) (dto.TerminalLayout, error) {
		out := dto.TerminalLayout{Sessions: []dto.TerminalSavedSession{}}
		d, err := s.needStore()
		if err != nil {
			return out, err
		}
		out.Restore = settings.Get[bool](d.settings, settings.KeyTerminalRestore)
		out.RestoreContent = settings.Get[bool](d.settings, settings.KeyTerminalRestoreContent)
		layout, list, err := d.store.Layout(ctx)
		if err != nil {
			return out, err
		}
		out.Layout = layout
		for _, x := range list {
			out.Sessions = append(out.Sessions, dto.TerminalSavedSession{
				ID: x.ID, Title: x.Title, ShellID: x.ShellID, ProfileID: x.ProfileID, ProjectID: x.ProjectID, Dir: x.Dir,
				Exited: x.Exited, Content: x.Content,
			})
		}
		return out, nil
	})
}

// Restore opens a new terminal for a saved one: same shell, profile and
// folder. No command runs again, except an approved startup command when
// the setting allows it.
func (s *TerminalService) Restore(ctx context.Context, saved dto.TerminalSavedSession, cols, rows int) (dto.TerminalSession, error) {
	return invoke(ctx, s.logger, "TerminalService.Restore", func(ctx context.Context) (dto.TerminalSession, error) {
		d, err := s.needStore()
		if err != nil {
			return dto.TerminalSession{}, err
		}
		if err := validSize(cols, rows); err != nil {
			return dto.TerminalSession{}, err
		}
		projectDir, err := s.projectDir(ctx, saved.ProjectID)
		if err != nil {
			projectDir, saved.ProjectID = "", "" // the project was removed
		}
		o := terminal.Options{ShellID: saved.ShellID, Dir: projectDir, Cols: cols, Rows: rows, Title: saved.Title, ProjectID: saved.ProjectID}
		if saved.ProfileID != "" {
			runStartup := settings.Get[bool](d.settings, settings.KeyTerminalRunStartup)
			if err := s.applyProfile(ctx, saved.ProfileID, saved.ProjectID, projectDir, &o, runStartup); err != nil {
				o.ProfileID = "" // the profile was removed: plain shell
			}
			o.Title = saved.Title
		} else if saved.Dir != "" {
			o.Dir = saved.Dir
		}
		if o.ShellID == "" {
			o.ShellID = s.defaultShell(ctx)
		}
		sess, err := s.manager.Open(ctx, o)
		if err != nil && o.Dir != projectDir {
			// The folder no longer exists: the project root, or home.
			o.Dir = projectDir
			sess, err = s.manager.Open(ctx, o)
		}
		if err != nil {
			return dto.TerminalSession{}, err
		}
		return toSession(sess), nil
	})
}
