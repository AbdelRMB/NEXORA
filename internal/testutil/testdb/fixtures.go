package testdb

import (
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/db"
)

// Project is a row of the projects table. Empty fields get defaults:
// Name "project-<ID>", Path a folder under the test's temporary folder
// (not created), Source "discovered", Status "active".
type Project struct {
	ID           string
	Name         string
	Path         string
	Source       string // "discovered" or "manual"
	Status       string // "active", "missing", "archived"…
	Description  string
	Favorite     bool
	Volume       string
	Technologies []string
	Tags         []string
	Repo         *Repository // nil: not a Git repository
}

// Repository is the Git part of a project.
type Repository struct {
	Branch string // default "main"
	GitDir string // default <project path>/.git
	// Status columns, written only when Checked is true.
	Checked     bool
	Upstream    string
	Ahead       *int
	Behind      *int
	Staged      int
	Unstaged    int
	Untracked   int
	Conflicts   int
	StatusError string
	Remote      *Remote // primary remote
}

// Remote is the primary remote of a repository.
type Remote struct {
	Provider string // default "github"
	Host     string // default "github.com"
	Owner    string
	Name     string
	URL      string // default https://<host>/<owner>/<name>
}

// Int returns a pointer to v, for the optional counters.
func Int(v int) *int { return &v }

// InsertProject inserts p, its technologies, tags, repository and remote,
// and returns it with its defaults filled in.
func InsertProject(tb testing.TB, d *db.DB, p Project) Project {
	tb.Helper()
	if p.Name == "" {
		p.Name = "project-" + p.ID
	}
	if p.Path == "" {
		p.Path = filepath.Join(tb.TempDir(), p.Name)
	}
	if p.Source == "" {
		p.Source = "discovered"
	}
	if p.Status == "" {
		p.Status = "active"
	}
	Exec(tb, d, `INSERT INTO projects (id, name, path, path_key, source, status, is_favorite, is_git, volume_id,
		description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), 1, 1)`,
		p.ID, p.Name, p.Path, p.Path, p.Source, p.Status, boolInt(p.Favorite), boolInt(p.Repo != nil), p.Volume,
		p.Description)
	for _, tech := range p.Technologies {
		Exec(tb, d, `INSERT INTO project_technologies (project_id, technology) VALUES (?, ?)`, p.ID, tech)
	}
	for _, tag := range p.Tags {
		Exec(tb, d, `INSERT INTO tags (id, name, color) VALUES (?, ?, '#ff0000') ON CONFLICT DO NOTHING`, "tag-"+tag, tag)
		Exec(tb, d, `INSERT INTO project_tags (project_id, tag_id) VALUES (?, ?)`, p.ID, "tag-"+tag)
	}
	if p.Repo != nil {
		insertRepository(tb, d, p)
	}
	return p
}

// RepositoryID is the ID InsertProject gives to the repository of a project.
func RepositoryID(projectID string) string { return "r-" + projectID }

func insertRepository(tb testing.TB, d *db.DB, p Project) {
	tb.Helper()
	r := *p.Repo
	if r.Branch == "" {
		r.Branch = "main"
	}
	if r.GitDir == "" {
		r.GitDir = filepath.Join(p.Path, ".git")
	}
	id := RepositoryID(p.ID)
	Exec(tb, d, `INSERT INTO git_repositories (id, project_id, kind, git_dir, head_branch) VALUES (?, ?, 'repository', ?, ?)`,
		id, p.ID, r.GitDir, r.Branch)
	if r.Checked {
		Exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, upstream = NULLIF(?, ''), ahead = ?, behind = ?,
			staged_count = ?, unstaged_count = ?, untracked_count = ?, conflict_count = ?, status_error = NULLIF(?, '')
			WHERE id = ?`,
			r.Upstream, r.Ahead, r.Behind, r.Staged, r.Unstaged, r.Untracked, r.Conflicts, r.StatusError, id)
	}
	if m := r.Remote; m != nil {
		provider, host := m.Provider, m.Host
		if provider == "" {
			provider = "github"
		}
		if host == "" {
			host = "github.com"
		}
		url := m.URL
		if url == "" {
			url = "https://" + host + "/" + m.Owner + "/" + m.Name
		}
		Exec(tb, d, `INSERT INTO git_remotes (id, repository_id, name, fetch_url, provider, host, owner, repo_name, is_primary)
			VALUES (?, ?, 'origin', ?, ?, ?, ?, ?, 1)`, "m-"+p.ID, id, url, provider, host, m.Owner, m.Name)
	}
}

func boolInt(b bool) int {
	if b {
		return 1
	}
	return 0
}
