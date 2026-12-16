package dto

// GitHubAccount is the connected account (never its token).
type GitHubAccount struct {
	ID        string   `json:"id"`
	Login     string   `json:"login"`
	Name      string   `json:"name"`
	AvatarURL string   `json:"avatarUrl"`
	Scopes    []string `json:"scopes"`
	Method    string   `json:"method"` // device or pat
	Status    string   `json:"status"` // connected or expired
	CheckedAt int64    `json:"checkedAt"`
}

// GitHubRate is the state of the API quota.
type GitHubRate struct {
	Limit       int   `json:"limit"`
	Remaining   int   `json:"remaining"`
	Reset       int64 `json:"reset"`
	PausedUntil int64 `json:"pausedUntil"`
}

// GitHubStatus is the state of the GitHub connection.
type GitHubStatus struct {
	Account *GitHubAccount `json:"account"`
	// DeviceFlow is false when this build has no OAuth client ID: only a
	// personal access token can be used.
	DeviceFlow bool       `json:"deviceFlow"`
	Online     bool       `json:"online"`
	Rate       GitHubRate `json:"rate"`
	// BaseScopes are always asked for; ExtraScopes may be added on demand.
	BaseScopes  []string `json:"baseScopes"`
	ExtraScopes []string `json:"extraScopes"`
}

// GitHubDevice is what the user needs to approve a connection.
type GitHubDevice struct {
	ID              string `json:"id"`
	UserCode        string `json:"userCode"`
	VerificationURI string `json:"verificationUri"`
	ExpiresAt       int64  `json:"expiresAt"`
}

// GitHubRepo is a local repository linked to GitHub.
type GitHubRepo struct {
	ProjectID     string `json:"projectId"`
	Title         string `json:"title"`
	Path          string `json:"path"`
	VolumeID      string `json:"volumeId"`
	ProjectStatus string `json:"projectStatus"`
	Owner         string `json:"owner"`
	Name          string `json:"name"`
	Remote        string `json:"remote"`
	RemoteURL     string `json:"remoteUrl"`
	// Level: 2 GitHub remote not verified, 3 accessible, 4 unavailable.
	Level int `json:"level"`
	// Access: accessible, not_found, forbidden, org_restricted, network,
	// archived, unknown.
	Access        string `json:"access"`
	FullName      string `json:"fullName"`
	Description   string `json:"description"`
	Visibility    string `json:"visibility"`
	DefaultBranch string `json:"defaultBranch"`
	Fork          bool   `json:"fork"`
	Parent        string `json:"parent"`
	Archived      bool   `json:"archived"`
	Stars         int64  `json:"stars"`
	CanPush       bool   `json:"canPush"`
	RenamedTo     string `json:"renamedTo"`
	HTMLURL       string `json:"htmlUrl"`
	PushedAt      int64  `json:"pushedAt"`
	CheckedAt     int64  `json:"checkedAt"`
	// Local state.
	Branch            string `json:"branch"`
	Upstream          string `json:"upstream"`
	Detached          bool   `json:"detached"`
	Ahead             int64  `json:"ahead"`
	Behind            int64  `json:"behind"`
	HasAheadBehind    bool   `json:"hasAheadBehind"`
	Changes           int64  `json:"changes"`
	LastCommitAt      int64  `json:"lastCommitAt"`
	LastCommitSubject string `json:"lastCommitSubject"`
	FetchedAt         int64  `json:"fetchedAt"`
	// Sync: SYNCED, AHEAD, BEHIND, DIVERGED, NO_UPSTREAM, DETACHED,
	// REMOTE_CHANGED_SINCE_FETCH, UNKNOWN. SyncSource: "fetch" (local
	// refs) or "github" (verified, at VerifiedAt).
	Sync          string `json:"sync"`
	SyncSource    string `json:"syncSource"`
	VerifiedAt    int64  `json:"verifiedAt"`
	RemoteBehind  int64  `json:"remoteBehind"` // commits on GitHub not fetched yet
	RemoteChanged bool   `json:"remoteChanged"`
	Clones        int    `json:"clones"`
}

// GitHubRepositories lists the repositories linked to GitHub.
type GitHubRepositories struct {
	Items []GitHubRepo `json:"items"`
	// LocalOnly counts the Git repositories without a GitHub remote.
	LocalOnly int64 `json:"localOnly"`
	Connected bool  `json:"connected"`
}

// GitHubRemoteRepo is a repository of the account, for a clone.
type GitHubRemoteRepo struct {
	FullName    string `json:"fullName"`
	Description string `json:"description"`
	Private     bool   `json:"private"`
	Fork        bool   `json:"fork"`
	CloneURL    string `json:"cloneUrl"`
	SSHURL      string `json:"sshUrl"`
	PushedAt    string `json:"pushedAt"`
}

// GitHubOrg is an organisation of the account.
type GitHubOrg struct {
	Login     string `json:"login"`
	AvatarURL string `json:"avatarUrl"`
}

// GitHubCreateRequest creates a local repository, published or not.
type GitHubCreateRequest struct {
	Parent      string `json:"parent"`
	Name        string `json:"name"`
	Description string `json:"description"`
	Gitignore   string `json:"gitignore"` // template name, "" for none
	License     string `json:"license"`   // licence key, "" for none
	Readme      bool   `json:"readme"`
	Publish     bool   `json:"publish"`
	Org         string `json:"org"`
	Private     bool   `json:"private"`
}

// GitHubPublishRequest publishes a local repository on GitHub.
type GitHubPublishRequest struct {
	Name        string `json:"name"`
	Description string `json:"description"`
	Org         string `json:"org"`
	Private     bool   `json:"private"`
}

// GitHubCollaborator may be credited as co-author.
type GitHubCollaborator struct {
	Login string `json:"login"`
	Email string `json:"email"`
}

// GitHubAttribution compares the Git identity with the account.
type GitHubAttribution struct {
	Connected     bool     `json:"connected"`
	IdentityEmail string   `json:"identityEmail"`
	AccountEmails []string `json:"accountEmails"`
	NoReply       string   `json:"noReply"`
	// Matches is true when commits will be attributed to the account.
	Matches bool `json:"matches"`
}

// GitBranchComparison compares two branches.
type GitBranchComparison struct {
	Ahead   int           `json:"ahead"`
	Behind  int           `json:"behind"`
	Commits []GitCommit   `json:"commits"`
	Files   []GitFileDiff `json:"files"`
}
