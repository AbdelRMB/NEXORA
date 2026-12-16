package terminal

import (
	"context"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"path/filepath"
	"regexp"
	"slices"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// Fingerprint is the SHA-256 of a command, kept when the user approves it:
// any change of the text needs a new approval.
func Fingerprint(command string) string {
	sum := sha256.Sum256([]byte(command))
	return hex.EncodeToString(sum[:])
}

// Profile kinds and folder modes.
var (
	ProfileKinds = []string{"general", "frontend", "backend", "tests", "git", "custom"}
	DirModes     = []string{"project", "relative", "custom", "home"}
)

// Profile describes how to open a terminal.
type Profile struct {
	ID        string
	ProjectID string // "" : global
	Name      string
	Kind      string
	ShellID   string // "" : the default shell
	Args      string
	DirMode   string
	DirValue  string
	Env       map[string]string
	// Startup is typed once the shell starts, only when Approved.
	Startup  string
	Approved bool
	Icon     string
	Color    string
	Position int64
}

// Command is a saved command.
type Command struct {
	ID        string
	ProjectID string // "" : global
	Name      string
	Command   string
	Dir       string // relative to the project
	ProfileID string
	Favorite  bool
	Button    bool // shown as a launch button
	// Approved is true when the text was approved ("do not ask again").
	Approved  bool
	RunCount  int64
	LastRunAt int64
	Position  int64
}

// HistoryEntry is a command run by the application.
type HistoryEntry struct {
	ID        string
	CommandID string
	ProjectID string
	Name      string
	Command   string
	SessionID string
	RanAt     int64
	ExitCode  *int64 // nil: unknown (typed in an interactive shell)
}

// Limits of the saved data.
const (
	maxName     = 80
	maxCommand  = 4096
	maxArgs     = 1024
	maxEnvVars  = 50
	maxEnvValue = 4096
	// HistoryKept is the number of history entries kept.
	HistoryKept = 1000
	// MaxLayout bounds the saved tabs and splits; MaxContent the saved
	// screen of one terminal; MaxSavedSessions the terminals restored.
	MaxLayout        = 64 << 10
	MaxContent       = 512 << 10
	MaxSavedSessions = 50
)

var envName = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*$`)

// Store keeps the profiles, the saved commands, the history and the
// terminals to restore.
type Store struct {
	db    *db.DB
	clock core.Clock
}

// NewStore returns a Store.
func NewStore(database *db.DB, clock core.Clock) *Store { return &Store{db: database, clock: clock} }

func invalid(field string) error { return core.E(core.CodeInvalidArgument, nil, "field", field) }

func validText(s string, limit int, newlines bool) bool {
	if len(s) > limit || strings.ContainsRune(s, 0) {
		return false
	}
	return newlines || !strings.ContainsAny(s, "\r\n")
}

// checkRelativeDir refuses a folder that is not inside the project.
func checkRelativeDir(dir string) error {
	if dir == "" {
		return nil
	}
	// Windows-shaped absolute paths are refused on every system: a drive
	// ("C:") or a leading separator is never relative to the project.
	windowsAbs := strings.Contains(dir, ":") || strings.HasPrefix(dir, "\\") || strings.HasPrefix(dir, "/")
	if windowsAbs || filepath.IsAbs(dir) || filepath.VolumeName(dir) != "" || !filepath.IsLocal(dir) || len(dir) > 1024 {
		return invalid("dir")
	}
	return nil
}

func (p *Profile) validate() error {
	p.Name = strings.TrimSpace(p.Name)
	switch {
	case p.Name == "" || !validText(p.Name, maxName, false):
		return invalid("name")
	case !slices.Contains(ProfileKinds, p.Kind):
		return invalid("kind")
	case !validText(p.ShellID, 128, false):
		return invalid("shell")
	case !validText(p.Args, maxArgs, false):
		return invalid("args")
	case !slices.Contains(DirModes, p.DirMode):
		return invalid("dirMode")
	case !validText(p.Startup, maxCommand, false):
		return invalid("startup")
	case !validText(p.Icon, 64, false) || !validText(p.Color, 16, false):
		return invalid("style")
	case len(p.Env) > maxEnvVars:
		return invalid("env")
	}
	if _, err := splitArgs(p.Args); err != nil {
		return invalid("args")
	}
	for k, v := range p.Env {
		if !envName.MatchString(k) || !validText(v, maxEnvValue, false) {
			return invalid("env")
		}
	}
	switch p.DirMode {
	case "relative":
		if p.DirValue == "" {
			return invalid("dir")
		}
		if err := checkRelativeDir(p.DirValue); err != nil {
			return err
		}
	case "custom":
		clean, err := pathguard.Clean(p.DirValue)
		if err != nil || !filepath.IsAbs(clean) {
			return invalid("dir")
		}
		p.DirValue = clean
	default:
		p.DirValue = ""
	}
	return nil
}

func nullString(s string) sql.NullString { return sql.NullString{String: s, Valid: s != ""} }

func toProfile(r sqlc.TerminalProfile) Profile {
	p := Profile{
		ID: r.ID, ProjectID: r.ProjectID.String, Name: r.Name, Kind: r.Kind, ShellID: r.ShellID, Args: r.Args,
		DirMode: r.DirMode, DirValue: r.DirValue, Startup: r.StartupCommand, Icon: r.Icon, Color: r.Color, Position: r.Position,
		Approved: r.StartupCommand != "" && r.StartupHash == Fingerprint(r.StartupCommand),
	}
	_ = json.Unmarshal([]byte(r.EnvJson), &p.Env)
	if p.Env == nil {
		p.Env = map[string]string{}
	}
	return p
}

// Profiles lists the global profiles and those of a project.
func (s *Store) Profiles(ctx context.Context, projectID string) ([]Profile, error) {
	rows, err := s.db.Read().ListTerminalProfiles(ctx, nullString(projectID))
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]Profile, 0, len(rows))
	for _, r := range rows {
		out = append(out, toProfile(r))
	}
	return out, nil
}

// Profile reads one profile.
func (s *Store) Profile(ctx context.Context, id string) (Profile, error) {
	r, err := s.db.Read().GetTerminalProfile(ctx, id)
	if errors.Is(err, sql.ErrNoRows) {
		return Profile{}, core.E(core.CodeNotFound, nil)
	}
	if err != nil {
		return Profile{}, db.Err(err)
	}
	return toProfile(r), nil
}

// SaveProfile creates (empty ID) or updates a profile. A changed startup
// command loses its approval.
func (s *Store) SaveProfile(ctx context.Context, p Profile) (Profile, error) {
	if err := p.validate(); err != nil {
		return Profile{}, err
	}
	env, err := json.Marshal(p.Env)
	if err != nil {
		return Profile{}, core.E(core.CodeInternal, err)
	}
	now := s.clock.Now().UnixMilli()
	hash := ""
	created := now
	if p.ID != "" {
		old, err := s.Profile(ctx, p.ID)
		if err != nil {
			return Profile{}, err
		}
		if old.ProjectID != p.ProjectID {
			return Profile{}, invalid("projectId")
		}
		if old.Approved && old.Startup == p.Startup {
			hash = Fingerprint(p.Startup)
		}
		p.Position = old.Position
	} else {
		p.ID = core.NewID().String()
		pos, err := s.db.Read().NextTerminalProfilePosition(ctx, nullString(p.ProjectID))
		if err != nil {
			return Profile{}, db.Err(err)
		}
		p.Position = pos
	}
	err = s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpsertTerminalProfile(ctx, sqlc.UpsertTerminalProfileParams{
			ID: p.ID, ProjectID: nullString(p.ProjectID), Name: p.Name, Kind: p.Kind, ShellID: p.ShellID, Args: p.Args,
			DirMode: p.DirMode, DirValue: p.DirValue, EnvJson: string(env), StartupCommand: p.Startup, StartupHash: hash,
			Icon: p.Icon, Color: p.Color, Position: p.Position, CreatedAt: created, UpdatedAt: now,
		})
	})
	if err != nil {
		return Profile{}, db.Err(err)
	}
	return s.Profile(ctx, p.ID)
}

// DuplicateProfile copies a profile; the copy keeps no approval.
func (s *Store) DuplicateProfile(ctx context.Context, id, copyName string) (Profile, error) {
	p, err := s.Profile(ctx, id)
	if err != nil {
		return Profile{}, err
	}
	p.ID, p.Name = "", copyName
	return s.SaveProfile(ctx, p)
}

// DeleteProfile removes a profile.
func (s *Store) DeleteProfile(ctx context.Context, id string) error {
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error { return q.DeleteTerminalProfile(ctx, id) }))
}

// ReorderProfiles saves the order of profiles.
func (s *Store) ReorderProfiles(ctx context.Context, ids []string) error {
	if len(ids) > 500 {
		return invalid("ids")
	}
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		for i, id := range ids {
			if err := q.SetTerminalProfilePosition(ctx, sqlc.SetTerminalProfilePositionParams{Position: int64(i), ID: id}); err != nil {
				return err
			}
		}
		return nil
	}))
}

// ApproveStartup records that the user approved the startup command of a
// profile as it is now.
func (s *Store) ApproveStartup(ctx context.Context, id string) error {
	p, err := s.Profile(ctx, id)
	if err != nil {
		return err
	}
	if p.Startup == "" {
		return invalid("startup")
	}
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetTerminalProfileStartupHash(ctx, sqlc.SetTerminalProfileStartupHashParams{StartupHash: Fingerprint(p.Startup), ID: id})
	}))
}

// ResolveDir gives the folder a profile opens in. projectPath is the
// project of the terminal ("" without one).
func ResolveDir(p Profile, projectPath string) (string, error) {
	switch p.DirMode {
	case "project":
		return projectPath, nil
	case "relative":
		if projectPath == "" {
			return "", invalid("dir")
		}
		guard, err := pathguard.New(projectPath)
		if err != nil {
			return "", err
		}
		return guard.Join(projectPath, p.DirValue)
	case "custom":
		return p.DirValue, nil
	default:
		return "", nil
	}
}

// ProfileArgs splits the extra arguments of a profile.
func ProfileArgs(p Profile) ([]string, error) { return splitArgs(p.Args) }

func (c *Command) validate() error {
	c.Name = strings.TrimSpace(c.Name)
	switch {
	case c.Name == "" || !validText(c.Name, maxName, false):
		return invalid("name")
	case strings.TrimSpace(c.Command) == "" || !validText(c.Command, maxCommand, false):
		return invalid("command")
	}
	return checkRelativeDir(c.Dir)
}

func toCommand(r sqlc.SavedCommand) Command {
	return Command{
		ID: r.ID, ProjectID: r.ProjectID.String, Name: r.Name, Command: r.Command, Dir: r.Dir, ProfileID: r.ProfileID.String,
		Favorite: r.Favorite == 1, Button: r.Button == 1, Approved: r.ApprovedHash == Fingerprint(r.Command),
		RunCount: r.RunCount, LastRunAt: r.LastRunAt.Int64, Position: r.Position,
	}
}

func b2i(b bool) int64 {
	if b {
		return 1
	}
	return 0
}

// Commands lists the global saved commands and those of a project.
func (s *Store) Commands(ctx context.Context, projectID string) ([]Command, error) {
	rows, err := s.db.Read().ListSavedCommands(ctx, nullString(projectID))
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]Command, 0, len(rows))
	for _, r := range rows {
		out = append(out, toCommand(r))
	}
	return out, nil
}

// Command reads one saved command.
func (s *Store) Command(ctx context.Context, id string) (Command, error) {
	r, err := s.db.Read().GetSavedCommand(ctx, id)
	if errors.Is(err, sql.ErrNoRows) {
		return Command{}, core.E(core.CodeNotFound, nil)
	}
	if err != nil {
		return Command{}, db.Err(err)
	}
	return toCommand(r), nil
}

// SaveCommand creates (empty ID) or updates a saved command. A changed
// text loses its approval.
func (s *Store) SaveCommand(ctx context.Context, c Command) (Command, error) {
	if err := c.validate(); err != nil {
		return Command{}, err
	}
	hash := ""
	created := s.clock.Now().UnixMilli()
	if c.ID != "" {
		old, err := s.Command(ctx, c.ID)
		if err != nil {
			return Command{}, err
		}
		if old.ProjectID != c.ProjectID {
			return Command{}, invalid("projectId")
		}
		if old.Approved && old.Command == c.Command {
			hash = Fingerprint(c.Command)
		}
		c.Position = old.Position
	} else {
		c.ID = core.NewID().String()
		pos, err := s.db.Read().NextSavedCommandPosition(ctx, nullString(c.ProjectID))
		if err != nil {
			return Command{}, db.Err(err)
		}
		c.Position = pos
	}
	err := s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpsertSavedCommand(ctx, sqlc.UpsertSavedCommandParams{
			ID: c.ID, ProjectID: nullString(c.ProjectID), Name: c.Name, Command: c.Command, Dir: c.Dir,
			ProfileID: nullString(c.ProfileID), Favorite: b2i(c.Favorite), Button: b2i(c.Button), ApprovedHash: hash,
			Position: c.Position, CreatedAt: created,
		})
	})
	if err != nil {
		return Command{}, db.Err(err)
	}
	return s.Command(ctx, c.ID)
}

// DeleteCommand removes a saved command.
func (s *Store) DeleteCommand(ctx context.Context, id string) error {
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error { return q.DeleteSavedCommand(ctx, id) }))
}

// ApproveCommand records that the user approved a command as it is now
// ("run and do not ask again").
func (s *Store) ApproveCommand(ctx context.Context, id string) error {
	c, err := s.Command(ctx, id)
	if err != nil {
		return err
	}
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetSavedCommandApproval(ctx, sqlc.SetSavedCommandApprovalParams{ApprovedHash: Fingerprint(c.Command), ID: id})
	}))
}

// RecordRun adds a run to the history (and counts it on the saved
// command).
func (s *Store) RecordRun(ctx context.Context, e HistoryEntry) error {
	now := s.clock.Now().UnixMilli()
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		if e.CommandID != "" {
			if err := q.MarkSavedCommandRun(ctx, sqlc.MarkSavedCommandRunParams{LastRunAt: sql.NullInt64{Int64: now, Valid: true}, ID: e.CommandID}); err != nil {
				return err
			}
		}
		if err := q.InsertCommandHistory(ctx, sqlc.InsertCommandHistoryParams{
			ID: core.NewID().String(), CommandID: nullString(e.CommandID), ProjectID: nullString(e.ProjectID),
			Name: e.Name, Command: e.Command, SessionID: e.SessionID, RanAt: now,
		}); err != nil {
			return err
		}
		return q.PurgeCommandHistory(ctx, HistoryKept)
	}))
}

// RecordExit sets the exit code of the runs of a session.
func (s *Store) RecordExit(ctx context.Context, sessionID string, code int) error {
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetCommandHistoryExit(ctx, sqlc.SetCommandHistoryExitParams{ExitCode: sql.NullInt64{Int64: int64(code), Valid: true}, SessionID: sessionID})
	}))
}

// History lists the latest runs, of a project or of every project.
func (s *Store) History(ctx context.Context, projectID string, limit int) ([]HistoryEntry, error) {
	if limit <= 0 || limit > HistoryKept {
		limit = 100
	}
	rows, err := s.db.Read().ListCommandHistory(ctx, sqlc.ListCommandHistoryParams{ProjectID: nullString(projectID), MaxRows: int64(limit)})
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]HistoryEntry, 0, len(rows))
	for _, r := range rows {
		e := HistoryEntry{
			ID: r.ID, CommandID: r.CommandID.String, ProjectID: r.ProjectID.String, Name: r.Name, Command: r.Command,
			SessionID: r.SessionID, RanAt: r.RanAt,
		}
		if r.ExitCode.Valid {
			code := r.ExitCode.Int64
			e.ExitCode = &code
		}
		out = append(out, e)
	}
	return out, nil
}

// SavedSession is a terminal to restore.
type SavedSession struct {
	ID        string
	Title     string
	ShellID   string
	ProfileID string
	ProjectID string
	Dir       string
	Exited    bool
	// Content is the serialized screen, shown as "restored" (optional).
	Content string
}

// SaveLayout replaces the terminals to restore and their tabs and splits.
func (s *Store) SaveLayout(ctx context.Context, layout string, sessions []SavedSession) error {
	if len(layout) > MaxLayout || !json.Valid([]byte(layout)) {
		return invalid("layout")
	}
	if len(sessions) > MaxSavedSessions {
		return invalid("sessions")
	}
	for i := range sessions {
		x := &sessions[i]
		if _, err := core.ParseID(x.ID); err != nil {
			return invalid("id")
		}
		if !validText(x.Title, maxName, false) || !validText(x.ShellID, 128, false) || len(x.Content) > MaxContent {
			return invalid("session")
		}
		if x.Dir != "" {
			clean, err := pathguard.Clean(x.Dir)
			if err != nil {
				return err
			}
			x.Dir = clean
		}
	}
	now := s.clock.Now().UnixMilli()
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.ClearTerminalSessions(ctx); err != nil {
			return err
		}
		for i, x := range sessions {
			status := "running"
			if x.Exited {
				status = "exited"
			}
			var content []byte
			if x.Content != "" {
				content = []byte(x.Content)
			}
			if err := q.InsertTerminalSession(ctx, sqlc.InsertTerminalSessionParams{
				ID: x.ID, Position: int64(i), Title: x.Title, ShellID: x.ShellID, ProfileID: nullString(x.ProfileID),
				ProjectID: nullString(x.ProjectID), Dir: x.Dir, Status: status, Content: content, UpdatedAt: now,
			}); err != nil {
				return err
			}
		}
		return q.SetTerminalLayout(ctx, sqlc.SetTerminalLayoutParams{Data: layout, UpdatedAt: now})
	}))
}

// Layout reads the saved tabs and splits and their terminals.
func (s *Store) Layout(ctx context.Context) (string, []SavedSession, error) {
	layout, err := s.db.Read().GetTerminalLayout(ctx)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil, nil
	}
	if err != nil {
		return "", nil, db.Err(err)
	}
	rows, err := s.db.Read().ListTerminalSessions(ctx)
	if err != nil {
		return "", nil, db.Err(err)
	}
	out := make([]SavedSession, 0, len(rows))
	for _, r := range rows {
		out = append(out, SavedSession{
			ID: r.ID, Title: r.Title, ShellID: r.ShellID, ProfileID: r.ProfileID.String, ProjectID: r.ProjectID.String,
			Dir: r.Dir, Exited: r.Status == "exited", Content: string(r.Content),
		})
	}
	return layout, out, nil
}
