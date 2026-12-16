package dto

// ProjectFilter selects projects. Empty fields do not filter.
type ProjectFilter struct {
	Text string `json:"text"`
	// Statuses: active, missing, volume_unavailable, archived, hidden. Empty
	// means active, missing and volume_unavailable, unless AllStatuses.
	Statuses      []string `json:"statuses"`
	AllStatuses   bool     `json:"allStatuses"`
	Tags          []string `json:"tags"` // tag IDs
	Languages     []string `json:"languages"`
	Technologies  []string `json:"technologies"`
	FavoritesOnly bool     `json:"favoritesOnly"`
	VolumeID      string   `json:"volumeId"`
	// GitHub keeps the projects with (true) or without (false) a GitHub
	// remote; null does not filter.
	GitHub *bool `json:"github"`
	// GitStates: modified, ahead, behind, conflicts, clean (any of them).
	GitStates []string `json:"gitStates"`
	Limit     int      `json:"limit"` // 0 = 1000, the maximum
	Offset    int      `json:"offset"`
}

// ProjectTag is a label of a project.
type ProjectTag struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Color string `json:"color"` // #rrggbb, empty when none
}

// ProjectGit is the saved Git state of a project.
type ProjectGit struct {
	Kind     string `json:"kind"` // repository, worktree, submodule, bare
	Branch   string `json:"branch"`
	Detached bool   `json:"detached"`
	Unborn   bool   `json:"unborn"` // no commit yet
	Upstream string `json:"upstream"`
	// HasAheadBehind is false without an upstream.
	HasAheadBehind bool `json:"hasAheadBehind"`
	Ahead          int  `json:"ahead"`
	Behind         int  `json:"behind"`
	Staged         int  `json:"staged"`
	Unstaged       int  `json:"unstaged"`
	Untracked      int  `json:"untracked"`
	Conflicts      int  `json:"conflicts"`
	// CheckedAt is in milliseconds since the epoch, 0 when the status was
	// never read. ErrorCode is the code of the last failed read.
	CheckedAt int64  `json:"checkedAt"`
	ErrorCode string `json:"errorCode"`
	// LastCommitAt is in milliseconds since the epoch, 0 when unknown.
	LastCommitAt      int64  `json:"lastCommitAt"`
	LastCommitSubject string `json:"lastCommitSubject"`
	LastCommitAuthor  string `json:"lastCommitAuthor"`
}

// ProjectRemote is the primary remote of a project.
type ProjectRemote struct {
	Provider string `json:"provider"`
	Host     string `json:"host"`
	Owner    string `json:"owner"`
	Repo     string `json:"repo"`
	GitHub   bool   `json:"github"` // a github.com repository
	// Clones is the number of clones of this repository on the computer.
	Clones int `json:"clones"`
}

// ProjectSummary is a project as shown in lists.
type ProjectSummary struct {
	ID string `json:"id"`
	// Name is the folder name; Title is the display name, or Name.
	Name  string `json:"name"`
	Title string `json:"title"`
	Path  string `json:"path"`
	// Description is written by the user (searched by the list).
	Description string `json:"description"`
	// VolumeID is the drive of the project, empty when unknown.
	VolumeID     string       `json:"volumeId"`
	Language     string       `json:"language"` // empty when unknown
	Technologies []string     `json:"technologies"`
	Tags         []ProjectTag `json:"tags"`
	Source       string       `json:"source"` // discovered, manual
	Status       string       `json:"status"`
	Favorite     bool         `json:"favorite"`
	IsGit        bool         `json:"isGit"`
	CreatedAt    int64        `json:"createdAt"`    // milliseconds since the epoch
	LastOpenedAt int64        `json:"lastOpenedAt"` // 0: never
	// LastModifiedAt is the latest activity detected, 0 when unknown.
	LastModifiedAt int64 `json:"lastModifiedAt"`
	// Submodules counts the submodules of the repository, listed under it.
	Submodules int `json:"submodules"`
	// Workspace is the monorepo layout, nil when the project has none.
	Workspace *ProjectWorkspace `json:"workspace"`
	Git       *ProjectGit       `json:"git"`
	Remote    *ProjectRemote    `json:"remote"`
}

// ProjectPage is one page of projects.
type ProjectPage struct {
	Items   []ProjectSummary `json:"items"`
	Total   int              `json:"total"` // all pages
	Offset  int              `json:"offset"`
	Limit   int              `json:"limit"`
	HasMore bool             `json:"hasMore"`
}

// Project is the full description of a project.
type Project struct {
	Summary         ProjectSummary `json:"summary"`
	DisplayName     string         `json:"displayName"`
	Description     string         `json:"description"`
	Notes           string         `json:"notes"`
	Editor          string         `json:"editor"` // editor ID, empty: the default one
	Color           string         `json:"color"`
	Icon            string         `json:"icon"`
	PrimaryLanguage string         `json:"primaryLanguage"`
	VolumeID        string         `json:"volumeId"`
	// ParentID is the repository of a submodule, empty otherwise.
	ParentID string `json:"parentId"`
}

// ProjectMetadata are the fields of a project the user edits.
type ProjectMetadata struct {
	DisplayName string `json:"displayName"`
	Description string `json:"description"`
	Notes       string `json:"notes"`
	Editor      string `json:"editor"`
	Color       string `json:"color"` // #rrggbb or empty
	Icon        string `json:"icon"`
}

// Tag is a tag with the number of its projects.
type Tag struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Color    string `json:"color"`
	Projects int    `json:"projects"`
}

// Editor is an editor installed on the computer.
type Editor struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	Kind string `json:"kind"`
	// Default is true for the editor used when the project has none.
	Default bool `json:"default"`
}

// Activity is one event of a project. Kind and Params are translated by
// the interface.
type Activity struct {
	ID         string            `json:"id"`
	Kind       string            `json:"kind"` // opened, terminal, commit
	Params     map[string]string `json:"params"`
	OccurredAt int64             `json:"occurredAt"`
}

// ProjectWorkspace is the monorepo layout of a project.
type ProjectWorkspace struct {
	Kind    string   `json:"kind"`    // pnpm, npm, go, cargo, gradle
	Modules []string `json:"modules"` // folders relative to the project, with "/"
}
