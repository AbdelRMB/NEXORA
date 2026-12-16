package projects

import (
	"context"
	"database/sql"
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// Repository reads and changes the project catalogue. It never touches the
// files of a project: removing a project only removes it from the
// catalogue.
type Repository struct {
	db    *db.DB
	clock core.Clock
}

// NewRepository returns a Repository.
func NewRepository(database *db.DB, clock core.Clock) *Repository {
	return &Repository{db: database, clock: clock}
}

func (r *Repository) now() int64 { return core.UnixMilli(r.clock.Now()) }

// jsonList encodes values for a json_each filter. nil and empty encode as
// "[]", which means "any".
func jsonList[T ~string](values []T) (string, error) {
	if len(values) == 0 {
		return "[]", nil
	}
	data, err := json.Marshal(values)
	return string(data), err
}

func boolInt(b bool) int64 {
	if b {
		return 1
	}
	return 0
}

// List returns one page of the projects matching f, favorites first, then
// by name.
func (r *Repository) List(ctx context.Context, f Filter) (Page, error) {
	f, err := f.normalize()
	if err != nil {
		return Page{}, err
	}
	params := sqlc.ListProjectsParams{
		ID: f.ID, Text: f.Text, VolumeID: f.VolumeID, FavoritesOnly: boolInt(f.FavoritesOnly),
		Github: int64(-1), GithubOrManual: boolInt(f.GitHubOrManual),
		PageLimit: int64(f.Limit), PageOffset: int64(f.Offset),
	}
	if f.GitHub != nil {
		params.Github = boolInt(*f.GitHub)
	}
	lists := []struct {
		target *any
		value  func() (string, error)
	}{
		{&params.Statuses, func() (string, error) { return jsonList(f.Statuses) }},
		{&params.Tags, func() (string, error) { return jsonList(f.Tags) }},
		{&params.Languages, func() (string, error) { return jsonList(f.Languages) }},
		{&params.Technologies, func() (string, error) { return jsonList(f.Technologies) }},
		{&params.GitStates, func() (string, error) { return jsonList(f.GitStates) }},
	}
	for _, l := range lists {
		value, err := l.value()
		if err != nil {
			return Page{}, core.E(core.CodeInvalidArgument, err)
		}
		*l.target = value
	}

	rows, err := r.db.Read().ListProjects(ctx, params)
	if err != nil {
		return Page{}, db.Err(err)
	}
	page := Page{Items: make([]Project, 0, len(rows)), Offset: f.Offset, Limit: f.Limit}
	for _, row := range rows {
		p, err := fromRow(row)
		if err != nil {
			return Page{}, err
		}
		page.Items = append(page.Items, p)
		page.Total = int(row.Total)
	}
	if len(rows) == 0 && f.Offset > 0 {
		// Past the end: count without the offset.
		params.PageOffset, params.PageLimit = 0, 1
		if rows, err = r.db.Read().ListProjects(ctx, params); err != nil {
			return Page{}, db.Err(err)
		}
		if len(rows) > 0 {
			page.Total = int(rows[0].Total)
		}
	}
	return page, nil
}

func fromRow(row sqlc.ListProjectsRow) (Project, error) {
	p := Project{
		ID: row.ID, Name: row.Name, DisplayName: row.DisplayName.String, Path: row.Path,
		Description: row.Description.String, PrimaryLanguage: row.PrimaryLanguage.String,
		Source: Source(row.Source), Status: Status(row.Status),
		Favorite: row.IsFavorite == 1, IsGit: row.IsGit == 1, VolumeID: row.VolumeID.String,
		CreatedAt: row.CreatedAt, LastOpenedAt: row.LastOpenedAt.Int64, LastModifiedAt: row.LastModifiedAt.Int64,
		Technologies: []string{}, Tags: []Tag{},
	}
	if err := json.Unmarshal([]byte(row.TechnologiesJson), &p.Technologies); err != nil {
		return Project{}, core.E(core.CodeInternal, err)
	}
	if err := json.Unmarshal([]byte(row.TagsJson), &p.Tags); err != nil {
		return Project{}, core.E(core.CodeInternal, err)
	}
	slices.Sort(p.Technologies)
	p.Language = MainLanguage(p.PrimaryLanguage, row.DetectedLanguage.String, p.Technologies)
	p.Submodules = int(row.Submodules)
	p.Notes, p.Editor, p.Color, p.Icon = row.ShortNotes.String, row.EditorOverride.String, row.Color.String, row.Icon.String
	p.ParentID = row.ParentProjectID.String
	if row.WorkspaceKind != "" {
		p.Workspace.Kind = row.WorkspaceKind
		if err := json.Unmarshal([]byte(row.ModulesJson), &p.Workspace.Modules); err != nil {
			return Project{}, core.E(core.CodeInternal, err)
		}
	}
	if row.RepoKind != "" {
		p.Git = &GitSummary{
			Kind: row.RepoKind, Branch: row.HeadBranch.String, Commit: row.HeadCommit.String,
			Detached: row.IsDetached == 1, Unborn: row.IsUnborn == 1, Upstream: row.Upstream.String,
			HasAheadBehind: row.Ahead.Valid && row.Behind.Valid,
			Ahead:          int(row.Ahead.Int64), Behind: int(row.Behind.Int64),
			Staged: int(row.StagedCount), Unstaged: int(row.UnstagedCount),
			Untracked: int(row.UntrackedCount), Conflicts: int(row.ConflictCount),
			CheckedAt: row.StatusCheckedAt.Int64, ErrorCode: row.StatusError.String,
			LastCommitAt: row.LastCommitAt.Int64, LastCommitSubject: row.LastCommitSubject.String,
			LastCommitAuthor: row.LastCommitAuthor.String,
		}
	}
	if row.Provider != "" {
		p.Remote = &Remote{Provider: row.Provider, Host: row.Host, Owner: row.Owner, Repo: row.RepoName, Clones: int(row.Clones)}
	}
	return p, nil
}

// Get returns one project, whatever its status.
func (r *Repository) Get(ctx context.Context, id string) (Project, error) {
	if id == "" {
		return Project{}, invalidField("id")
	}
	page, err := r.List(ctx, Filter{ID: id, AllStatuses: true, Limit: 1})
	if err != nil {
		return Project{}, err
	}
	if len(page.Items) == 0 {
		return Project{}, core.E(core.CodeNotFound, nil)
	}
	return page.Items[0], nil
}

// NewProject describes a project to add.
type NewProject struct {
	Path   string // existing folder
	Name   string // empty: the folder name
	Source Source
	IsGit  bool
}

// Create adds a folder to the catalogue and returns the new project. A
// folder already in the catalogue returns CONFLICT.
func (r *Repository) Create(ctx context.Context, n NewProject) (Project, error) {
	clean, err := pathguard.Clean(n.Path)
	if err != nil {
		return Project{}, err
	}
	if filepath.Dir(clean) == clean {
		return Project{}, invalidField("path")
	}
	if info, err := os.Stat(clean); err != nil || !info.IsDir() {
		return Project{}, core.E(core.CodePathNotFound, err, "path", clean)
	}
	if n.Source != SourceDiscovered && n.Source != SourceManual {
		return Project{}, invalidField("source")
	}
	name := strings.TrimSpace(n.Name)
	if name == "" {
		name = filepath.Base(clean)
	}
	id := core.NewID().String()
	now := r.now()
	err = r.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.InsertProject(ctx, sqlc.InsertProjectParams{
			ID: id, Name: name, Path: clean, PathKey: pathguard.Key(clean), Source: string(n.Source),
			IsGit: boolInt(n.IsGit), CreatedAt: now, UpdatedAt: now,
		})
	})
	if err != nil {
		return Project{}, err
	}
	return r.Get(ctx, id)
}

// Metadata are the fields of a project the user edits.
type Metadata struct {
	DisplayName string
	Description string
	Notes       string // short notes shown on the overview
	Editor      string // editor of this project (editors.Editor ID), empty: the default one
	Color       string // #rrggbb, empty: none
	Icon        string // icon name, empty: the language icon
}

// Metadata limits, in characters.
const (
	maxDisplayName = 120
	maxDescription = 2000
	maxNotes       = 2000
	maxEditor      = 500
	maxIcon        = 64
)

func optional(s string) sql.NullString {
	s = strings.TrimSpace(s)
	return sql.NullString{String: s, Valid: s != ""}
}

func isColor(s string) bool {
	if len(s) != 7 || s[0] != '#' {
		return false
	}
	for _, c := range s[1:] {
		if !strings.ContainsRune("0123456789abcdefABCDEF", c) {
			return false
		}
	}
	return true
}

func (m Metadata) validate() error {
	checks := []struct {
		field string
		value string
		max   int
	}{
		{"displayName", m.DisplayName, maxDisplayName},
		{"description", m.Description, maxDescription},
		{"notes", m.Notes, maxNotes},
		{"editor", m.Editor, maxEditor},
		{"icon", m.Icon, maxIcon},
	}
	for _, c := range checks {
		if utf8.RuneCountInString(strings.TrimSpace(c.value)) > c.max || strings.ContainsRune(c.value, 0) {
			return invalidField(c.field)
		}
	}
	if color := strings.TrimSpace(m.Color); color != "" && !isColor(color) {
		return invalidField("color")
	}
	return nil
}

// Update replaces the editable metadata of a project.
func (r *Repository) Update(ctx context.Context, id string, m Metadata) error {
	if err := m.validate(); err != nil {
		return err
	}
	return r.exec(ctx, func(q *sqlc.Queries) (int64, error) {
		return q.UpdateProjectMetadata(ctx, sqlc.UpdateProjectMetadataParams{
			DisplayName: optional(m.DisplayName), Description: optional(m.Description),
			EditorOverride: optional(m.Editor), Color: optional(strings.ToLower(m.Color)), Icon: optional(m.Icon),
			ShortNotes: optional(m.Notes),
			UpdatedAt:  r.now(), ID: id,
		})
	})
}

// SetFavorite marks a project as favorite, or not.
func (r *Repository) SetFavorite(ctx context.Context, id string, favorite bool) error {
	return r.exec(ctx, func(q *sqlc.Queries) (int64, error) {
		return q.SetProjectFavorite(ctx, sqlc.SetProjectFavoriteParams{IsFavorite: boolInt(favorite), UpdatedAt: r.now(), ID: id})
	})
}

// SetStatus archives, hides or restores (active) a project. A project that
// is missing or on an unplugged drive cannot change status: NOT_FOUND.
func (r *Repository) SetStatus(ctx context.Context, id string, status Status) error {
	if status != StatusActive && status != StatusArchived && status != StatusHidden {
		return invalidField("status")
	}
	return r.exec(ctx, func(q *sqlc.Queries) (int64, error) {
		return q.SetProjectUserStatus(ctx, sqlc.SetProjectUserStatusParams{Status: string(status), UpdatedAt: r.now(), ID: id})
	})
}

// Remove deletes a project from the catalogue with its derived data (Git
// state, technologies, tags). The folder on the disk is left untouched.
func (r *Repository) Remove(ctx context.Context, id string) error {
	return r.exec(ctx, func(q *sqlc.Queries) (int64, error) { return q.RemoveProject(ctx, id) })
}

// exec runs a single-row change; no row changed returns NOT_FOUND.
func (r *Repository) exec(ctx context.Context, fn func(q *sqlc.Queries) (int64, error)) error {
	return r.db.Tx(ctx, func(q *sqlc.Queries) error {
		n, err := fn(q)
		if err != nil {
			return err
		}
		if n == 0 {
			return core.E(core.CodeNotFound, nil)
		}
		return nil
	})
}
