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

// GitCommit is a commit of the history.
type GitCommit struct {
	Hash        string   `json:"hash"`
	Parents     []string `json:"parents"`
	AuthorName  string   `json:"authorName"`
	AuthorEmail string   `json:"authorEmail"`
	AuthorTime  int64    `json:"authorTime"` // milliseconds since the epoch
	Subject     string   `json:"subject"`
	Refs        []string `json:"refs"`
}

// GitRemote is a remote of a repository (credentials removed).
type GitRemote struct {
	Name     string `json:"name"`
	FetchURL string `json:"fetchUrl"`
	PushURL  string `json:"pushUrl"` // empty when it is the fetch URL
}

// GitDetails is everything the Git view of a project shows besides the
// changed files.
type GitDetails struct {
	Status GitStatus `json:"status"`
	// Operation in progress: "", merge, rebase, cherry-pick, revert, bisect.
	Operation string `json:"operation"`
	// FetchedAt is the time of the last fetch in milliseconds, 0 if never.
	FetchedAt     int64       `json:"fetchedAt"`
	LastCommit    *GitCommit  `json:"lastCommit"`
	IdentityName  string      `json:"identityName"`
	IdentityEmail string      `json:"identityEmail"`
	Remotes       []GitRemote `json:"remotes"`
	// Protected is true when the current branch is in git.protectedBranches.
	Protected bool `json:"protected"`
	// TrackedFiles and GitBytes describe the size; Large is true above the
	// thresholds (the interface warns).
	TrackedFiles int   `json:"trackedFiles"`
	GitBytes     int64 `json:"gitBytes"`
	Large        bool  `json:"large"`
}

// GitDiffLine is a line of a hunk.
type GitDiffLine struct {
	Kind      string `json:"kind"` // context, added, deleted
	Text      string `json:"text"`
	Old       int    `json:"old"`
	New       int    `json:"new"`
	NoNewline bool   `json:"noNewline"`
}

// GitHunk is a block of changes.
type GitHunk struct {
	Header   string        `json:"header"`
	OldStart int           `json:"oldStart"`
	NewStart int           `json:"newStart"`
	Lines    []GitDiffLine `json:"lines"`
}

// GitFileDiff is the diff of one file.
type GitFileDiff struct {
	Path       string    `json:"path"`
	OldPath    string    `json:"oldPath"`
	Status     string    `json:"status"` // modified, added, deleted, renamed, copied
	OldMode    string    `json:"oldMode"`
	NewMode    string    `json:"newMode"`
	Binary     bool      `json:"binary"`
	Similarity int       `json:"similarity"`
	Additions  int       `json:"additions"`
	Deletions  int       `json:"deletions"`
	Hunks      []GitHunk `json:"hunks"`
}

// GitDiff is the diff of a changed file.
type GitDiff struct {
	File GitFileDiff `json:"file"`
	// TooLarge: the diff was not read (Size bytes); ask again with full.
	TooLarge bool `json:"tooLarge"`
	Size     int  `json:"size"`
}

// GitDiffRequest selects the diff of a changed file.
type GitDiffRequest struct {
	Path string `json:"path"`
	// Side: unstaged, staged or untracked.
	Side             string `json:"side"`
	IgnoreWhitespace bool   `json:"ignoreWhitespace"`
	Full             bool   `json:"full"`
}

// GitImages are the two versions of an image, as data URLs ("" when the
// side does not exist or is not an image).
type GitImages struct {
	Before string `json:"before"`
	After  string `json:"after"`
}

// GitCommitDetail is a commit with its changed files.
type GitCommitDetail struct {
	Commit GitCommit     `json:"commit"`
	Files  []GitFileDiff `json:"files"`
	// Truncated: the patch was too large, files have no hunk.
	Truncated bool `json:"truncated"`
}

// GitWarning is a staged file worth a second look before a commit.
type GitWarning struct {
	Path string `json:"path"`
	// Reason: secret (likely credentials) or large.
	Reason string `json:"reason"`
	Size   int64  `json:"size"`
}

// GitBranch is a local or remote branch.
type GitBranch struct {
	Name           string `json:"name"`
	Remote         bool   `json:"remote"`
	Current        bool   `json:"current"`
	Commit         string `json:"commit"`
	Upstream       string `json:"upstream"`
	UpstreamGone   bool   `json:"upstreamGone"`
	HasAheadBehind bool   `json:"hasAheadBehind"`
	Ahead          int    `json:"ahead"`
	Behind         int    `json:"behind"`
	Date           int64  `json:"date"`
	Author         string `json:"author"`
	Subject        string `json:"subject"`
}

// GitLogRequest selects a page of history.
type GitLogRequest struct {
	Ref    string `json:"ref"`
	All    bool   `json:"all"`
	Path   string `json:"path"`
	Search string `json:"search"`
	Skip   int    `json:"skip"`
	Max    int    `json:"max"`
}

// GitPushRequest selects how to push.
type GitPushRequest struct {
	SetUpstream    bool   `json:"setUpstream"`
	Remote         string `json:"remote"`
	ForceWithLease bool   `json:"forceWithLease"`
	Tags           bool   `json:"tags"`
}

// GitStash is an entry of the stash list.
type GitStash struct {
	Index   int    `json:"index"`
	Commit  string `json:"commit"`
	Date    int64  `json:"date"`
	Message string `json:"message"`
}

// GitStashRequest selects what a stash keeps.
type GitStashRequest struct {
	Message    string `json:"message"`
	Untracked  bool   `json:"untracked"`
	StagedOnly bool   `json:"stagedOnly"`
}
