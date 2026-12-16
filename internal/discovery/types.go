package discovery

import (
	"sync"
	"sync/atomic"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/git/config"
	"github.com/AbdelRMB/NEXORA/internal/github/remoteurl"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// Mode selects what a scan covers.
type Mode string

// Scan modes.
const (
	// ModeFullComputer scans every included volume (fixed drives by default).
	ModeFullComputer Mode = "full_computer"
	// ModeSelectedRoots scans only the folders chosen by the user.
	ModeSelectedRoots Mode = "selected_roots"
	// ModeTargeted scans only Options.Targets (a drive, a folder), on
	// demand.
	ModeTargeted Mode = "targeted"
)

// MaxDepthLimit is the protective depth limit of the walker.
const MaxDepthLimit = 64

// Options are the user settings that shape a scan.
type Options struct {
	Mode               Mode
	DetectNonGit       bool // projects without Git, found by marker files
	GitHubOnly         bool // keep only repositories whose primary remote is on github.com
	NestedRepositories bool // look for repositories inside repositories
	FollowSymlinks     bool // follow links and junctions (with loop detection)
	IncludeBare        bool // recognise bare repositories
	Concurrency        int  // workers per volume, 0 = automatic
	MaxDepth           int  // 0 = MaxDepthLimit
	// SubmodulesAsProjects lists submodules as independent projects
	// instead of under their repository.
	SubmodulesAsProjects bool
	// Targets are the folders of a ModeTargeted scan.
	Targets []string
}

func (o Options) maxDepth() int {
	if o.MaxDepth <= 0 || o.MaxDepth > MaxDepthLimit {
		return MaxDepthLimit
	}
	return o.MaxDepth
}

// Kind is what a candidate is.
type Kind string

// Candidate kinds.
const (
	KindRepository Kind = "repository" // folder with a .git directory
	KindWorktree   Kind = "worktree"   // linked worktree (.git file, shared common directory)
	KindSubmodule  Kind = "submodule"  // .git file pointing into a parent repository
	KindBare       Kind = "bare"       // bare repository
	KindProject    Kind = "project"    // no Git, recognised by its marker files
)

// GitInfo is what discovery reads from a repository without running git.
type GitInfo struct {
	GitDir    string // folder holding HEAD
	CommonDir string // shared folder of a worktree, empty otherwise
	Head      config.Head
	Remotes   []RemoteInfo
	// Includes is true when the configuration includes other files: the
	// remotes read here may be incomplete until git itself is asked.
	Includes bool
}

// RemoteInfo is a remote with its URLs stripped of credentials.
type RemoteInfo struct {
	Name     string
	FetchURL string
	PushURL  string
	Parsed   remoteurl.Remote
	Primary  bool // "origin", or the first remote
}

// PrimaryRemote returns the primary remote, if any.
func (g *GitInfo) PrimaryRemote() (RemoteInfo, bool) {
	for _, r := range g.Remotes {
		if r.Primary {
			return r, true
		}
	}
	return RemoteInfo{}, false
}

// IsGitHub reports whether the primary remote is a github.com repository.
func (g *GitInfo) IsGitHub() bool {
	r, ok := g.PrimaryRemote()
	return ok && r.Parsed.IsGitHub()
}

// Candidate is a repository or project found by the walker.
type Candidate struct {
	Path         string
	Name         string
	Kind         Kind
	Git          *GitInfo // nil for a project without Git
	Technologies []projects.Detection
	LastActivity time.Time // latest change seen in the Git metadata, zero if unknown
	VolumeID     string
	// Parent is the repository of a submodule; empty for a project.
	Parent string
	// Workspace is the monorepo layout, when the project declares one.
	Workspace projects.Workspace
}

// Totals are the counters of a scan or of one of its roots.
type Totals struct {
	Visited  int64 `json:"visited"`  // folders listed
	Pruned   int64 `json:"pruned"`   // folders skipped (exclusions, depth, links)
	Denied   int64 `json:"denied"`   // folders that could not be read: access denied
	Errors   int64 `json:"errors"`   // other read errors (path too long, invalid name, vanished)
	Repos    int64 `json:"repos"`    // Git repositories
	GitHub   int64 `json:"github"`   // of which hosted on github.com
	Projects int64 `json:"projects"` // projects without Git
}

func (t *Totals) add(o Totals) {
	t.Visited += o.Visited
	t.Pruned += o.Pruned
	t.Denied += o.Denied
	t.Errors += o.Errors
	t.Repos += o.Repos
	t.GitHub += o.GitHub
	t.Projects += o.Projects
}

// maxErrorSamples bounds the paths kept for diagnosis.
const maxErrorSamples = 50

// counters are the live, concurrent counters of one root.
type counters struct {
	visited, pruned, denied, errors, repos, github, projects atomic.Int64
	current                                                  atomic.Pointer[string]

	mu      sync.Mutex
	samples []string
}

func (c *counters) snapshot() Totals {
	return Totals{
		Visited: c.visited.Load(), Pruned: c.pruned.Load(), Denied: c.denied.Load(), Errors: c.errors.Load(),
		Repos: c.repos.Load(), GitHub: c.github.Load(), Projects: c.projects.Load(),
	}
}

func (c *counters) sample(path string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if len(c.samples) < maxErrorSamples {
		c.samples = append(c.samples, path)
	}
}

func (c *counters) errorSamples() []string {
	c.mu.Lock()
	defer c.mu.Unlock()
	return append([]string(nil), c.samples...)
}
