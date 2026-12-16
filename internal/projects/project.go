package projects

import (
	"slices"
	"strings"
	"unicode/utf8"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Status is the lifecycle state of a project in the catalogue.
type Status string

// Project statuses. Missing and VolumeUnavailable are set by discovery;
// Archived and Hidden by the user.
const (
	StatusActive            Status = "active"
	StatusMissing           Status = "missing"            // folder gone
	StatusVolumeUnavailable Status = "volume_unavailable" // drive unplugged
	StatusArchived          Status = "archived"           // out of the default views, still searchable
	StatusHidden            Status = "hidden"             // only in the "hidden" view
)

// AllStatuses lists every status.
var AllStatuses = []Status{StatusActive, StatusMissing, StatusVolumeUnavailable, StatusArchived, StatusHidden}

// DefaultStatuses are the statuses shown when a filter names none.
var DefaultStatuses = []Status{StatusActive, StatusMissing, StatusVolumeUnavailable}

// Source tells how a project entered the catalogue.
type Source string

// Project sources.
const (
	SourceDiscovered Source = "discovered"
	SourceManual     Source = "manual"
)

// GitState is a Git condition a list can be filtered on.
type GitState string

// Git states. "modified" covers staged, unstaged and untracked changes.
const (
	GitModified  GitState = "modified"
	GitAhead     GitState = "ahead"
	GitBehind    GitState = "behind"
	GitConflicts GitState = "conflicts"
	GitClean     GitState = "clean"
)

// AllGitStates lists every Git state.
var AllGitStates = []GitState{GitModified, GitAhead, GitBehind, GitConflicts, GitClean}

// Tag is a label attached to projects.
type Tag struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Color string `json:"color"`
}

// GitSummary is the saved Git state of a repository.
type GitSummary struct {
	Kind     string // repository, worktree, submodule or bare
	Branch   string // empty when detached
	Commit   string
	Detached bool
	Unborn   bool // no commit yet
	Upstream string
	// HasAheadBehind is false when there is no upstream or it is gone.
	HasAheadBehind bool
	Ahead, Behind  int
	Staged         int
	Unstaged       int
	Untracked      int
	Conflicts      int
	// CheckedAt is when the status was last read (0: never). ErrorCode is
	// the code of the last failed read, empty on success.
	CheckedAt int64
	ErrorCode string
	// Last commit of HEAD (LastCommitAt in milliseconds, 0 when unknown).
	LastCommitAt      int64
	LastCommitSubject string
	LastCommitAuthor  string
}

// Remote is the primary remote of a repository.
type Remote struct {
	Provider string // github, gitlab, bitbucket, azure, other, local
	Host     string
	Owner    string
	Repo     string
	// Clones is the number of repositories of the computer with the same
	// primary remote, this one included.
	Clones int
}

// IsGitHub reports whether the remote is a github.com repository.
func (r Remote) IsGitHub() bool {
	return r.Provider == "github" && r.Host == "github.com" && r.Owner != "" && r.Repo != ""
}

// Project is a project of the catalogue.
type Project struct {
	ID          string
	Name        string // folder name, the reference
	DisplayName string // chosen by the user, empty when not set
	Path        string
	Description string
	// PrimaryLanguage is the language stored for the project; Language is
	// the one to show: PrimaryLanguage, or else deduced from Technologies.
	PrimaryLanguage string
	Language        string
	Technologies    []string
	Tags            []Tag
	Source          Source
	Status          Status
	Favorite        bool
	IsGit           bool
	VolumeID        string
	CreatedAt       int64 // milliseconds since the epoch
	LastOpenedAt    int64 // 0: never
	LastModifiedAt  int64 // 0: unknown
	// Submodules counts the submodules listed under this repository.
	Submodules int
	// Notes, Editor, Color and Icon are edited by the user (Metadata).
	Notes, Editor, Color, Icon string
	// ParentID is the repository of a submodule.
	ParentID string
	// Workspace is the monorepo layout; Kind is empty when none.
	Workspace Workspace
	Git       *GitSummary
	Remote    *Remote
}

// Title returns the name to show: the display name, or the folder name.
func (p Project) Title() string {
	if p.DisplayName != "" {
		return p.DisplayName
	}
	return p.Name
}

// MaxPageSize is the largest page returned by List. Catalogues beyond it
// are read page by page.
const MaxPageSize = 1000

// maxTextFilter bounds the search text.
const maxTextFilter = 200

// Filter selects projects. Empty fields do not filter.
type Filter struct {
	ID       string
	Text     string // name, display name, path, description or tag name
	Statuses []Status
	// AllStatuses lists projects of every status; otherwise an empty
	// Statuses means DefaultStatuses.
	AllStatuses   bool
	Tags          []string // tag IDs: any of them
	Languages     []string // primary language or language technology: any of them
	Technologies  []string // any of them
	FavoritesOnly bool
	VolumeID      string
	GitHub        *bool      // with (true) or without (false) a GitHub remote
	GitStates     []GitState // any of them
	// GitHubOrManual keeps the GitHub repositories and the folders added by
	// the user.
	GitHubOrManual bool
	Limit          int // 0 = MaxPageSize
	Offset         int
}

// Page is one page of a list.
type Page struct {
	Items  []Project
	Total  int // projects matching the filter, all pages included
	Offset int
	Limit  int
}

// HasMore reports whether more projects follow this page.
func (p Page) HasMore() bool { return p.Offset+len(p.Items) < p.Total }

func invalidField(field string) error {
	return core.E(core.CodeInvalidArgument, nil, "field", field)
}

// normalize validates f and applies the defaults.
func (f Filter) normalize() (Filter, error) {
	f.Text = strings.TrimSpace(f.Text)
	if utf8.RuneCountInString(f.Text) > maxTextFilter {
		return f, invalidField("text")
	}
	switch {
	case f.Limit == 0:
		f.Limit = MaxPageSize
	case f.Limit < 0 || f.Limit > MaxPageSize:
		return f, invalidField("limit")
	}
	if f.Offset < 0 {
		return f, invalidField("offset")
	}
	for _, s := range f.Statuses {
		if !slices.Contains(AllStatuses, s) {
			return f, invalidField("statuses")
		}
	}
	if len(f.Statuses) == 0 && !f.AllStatuses {
		f.Statuses = DefaultStatuses
	}
	if f.AllStatuses {
		f.Statuses = nil
	}
	for _, s := range f.GitStates {
		if !slices.Contains(AllGitStates, s) {
			return f, invalidField("gitStates")
		}
	}
	return f, nil
}

// languagePriority orders the technologies that are languages, the most
// specific first (TypeScript before Node, Kotlin before Gradle).
var languagePriority = []string{
	"typescript", "go", "rust", "python", "kotlin", "java", "csharp", "fsharp", "vbnet", "php", "ruby",
	"dart", "swift", "elixir", "deno", "node", "dotnet", "cmake",
}

// MainLanguage returns primary (chosen by the user) when it is set, else
// detected (from a sample of the files), else the language among
// technologies that best describes the project.
func MainLanguage(primary, detected string, technologies []string) string {
	if primary != "" {
		return primary
	}
	if detected != "" {
		return detected
	}
	for _, language := range languagePriority {
		if slices.Contains(technologies, language) {
			return language
		}
	}
	return ""
}
