package dto

// GitInfo describes the git installation.
type GitInfo struct {
	// Available is true when git is installed and recent enough.
	Available bool   `json:"available"`
	Version   string `json:"version"` // empty when git was not found
	Minimum   string `json:"minimum"`
	// ErrorCode is GIT_NOT_INSTALLED or GIT_VERSION_UNSUPPORTED when git
	// cannot be used.
	ErrorCode string `json:"errorCode"`
}

// GitHead is the position of a repository.
type GitHead struct {
	Branch   string `json:"branch"` // empty when detached
	Commit   string `json:"commit"` // empty without commit
	Detached bool   `json:"detached"`
	Unborn   bool   `json:"unborn"`
}

// GitEntry is a changed path.
type GitEntry struct {
	// Kind: changed, renamed, copied, unmerged, untracked, ignored.
	Kind     string `json:"kind"`
	Path     string `json:"path"`
	OrigPath string `json:"origPath"` // source of a rename or copy
	// Index and Worktree are the porcelain letters (M, T, A, D, R, C, U, or
	// "." when unchanged) of the staged and unstaged sides.
	Index     string `json:"index"`
	Worktree  string `json:"worktree"`
	Staged    bool   `json:"staged"`
	Unstaged  bool   `json:"unstaged"`
	Submodule bool   `json:"submodule"`
}

// GitStatus is the state of a repository.
type GitStatus struct {
	Head           GitHead    `json:"head"`
	Upstream       string     `json:"upstream"`
	HasAheadBehind bool       `json:"hasAheadBehind"`
	Ahead          int        `json:"ahead"`
	Behind         int        `json:"behind"`
	Staged         int        `json:"staged"`
	Unstaged       int        `json:"unstaged"`
	Untracked      int        `json:"untracked"`
	Conflicts      int        `json:"conflicts"`
	Entries        []GitEntry `json:"entries"`
	// Truncated is true when Entries holds only the first paths.
	Truncated bool `json:"truncated"`
}
