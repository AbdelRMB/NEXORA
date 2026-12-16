package github

import (
	"context"
	"fmt"
	"net/url"
	"regexp"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// Access says whether the connected account reaches a repository.
type Access string

// Accesses.
const (
	AccessAccessible    Access = "accessible"
	AccessNotFound      Access = "not_found"      // deleted, or private without access
	AccessForbidden     Access = "forbidden"      // access refused
	AccessOrgRestricted Access = "org_restricted" // the organisation restricts OAuth apps
	AccessNetwork       Access = "network"        // GitHub could not be reached
	AccessUnknown       Access = "unknown"        // not checked yet
)

// Repository is a repository as the API describes it.
type Repository struct {
	ID            int64  `json:"id"`
	Name          string `json:"name"`
	FullName      string `json:"full_name"`
	Description   string `json:"description"`
	Private       bool   `json:"private"`
	Visibility    string `json:"visibility"`
	DefaultBranch string `json:"default_branch"`
	Fork          bool   `json:"fork"`
	Archived      bool   `json:"archived"`
	Disabled      bool   `json:"disabled"`
	Stars         int    `json:"stargazers_count"`
	OpenIssues    int    `json:"open_issues_count"`
	PushedAt      string `json:"pushed_at"`
	HTMLURL       string `json:"html_url"`
	CloneURL      string `json:"clone_url"`
	SSHURL        string `json:"ssh_url"`
	Owner         struct {
		Login string `json:"login"`
		Type  string `json:"type"`
	} `json:"owner"`
	Parent *struct {
		FullName string `json:"full_name"`
		CloneURL string `json:"clone_url"`
	} `json:"parent"`
	Permissions struct {
		Admin bool `json:"admin"`
		Push  bool `json:"push"`
	} `json:"permissions"`
}

// namePart is a valid owner or repository name.
var namePart = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$`)

// ValidName checks an owner or a repository name before it is put in a URL.
func ValidName(s string) error {
	if !namePart.MatchString(s) || s == "." || s == ".." {
		return core.E(core.CodeInvalidArgument, nil, "field", "name")
	}
	return nil
}

// Key is the cache key of a repository: "github.com/owner/name".
func Key(owner, name string) string {
	return strings.ToLower("github.com/" + owner + "/" + name)
}

func repoPath(owner, name string) (string, error) {
	if err := ValidName(owner); err != nil {
		return "", err
	}
	if err := ValidName(name); err != nil {
		return "", err
	}
	return "/repos/" + owner + "/" + name, nil
}

// Repository reads a repository and records what is known of it: its
// metadata, or why it cannot be reached. A renamed or transferred
// repository (GitHub redirects) keeps its key and records its new name.
func (c *Client) Repository(ctx context.Context, p Priority, owner, name string, force bool) (Repository, Access, error) {
	path, err := repoPath(owner, name)
	if err != nil {
		return Repository{}, AccessUnknown, err
	}
	var repo Repository
	_, err = c.Get(ctx, p, path, TTLRepository, force, &repo)
	key := Key(owner, name)
	now := c.clock.Now().UnixMilli()
	if err != nil {
		access := accessOf(err)
		if access != AccessUnknown {
			if werr := c.db.Tx(ctx, func(q *sqlc.Queries) error {
				return q.SetGitHubRepositoryAccess(ctx, sqlc.SetGitHubRepositoryAccessParams{RepoKey: key, Access: string(access), CheckedAt: now})
			}); werr != nil {
				return Repository{}, access, db.Err(werr)
			}
		}
		return Repository{}, access, err
	}
	renamed := ""
	if !strings.EqualFold(repo.FullName, owner+"/"+name) {
		renamed = repo.FullName
	}
	parent := ""
	if repo.Parent != nil {
		parent = repo.Parent.FullName
	}
	pushed := int64(0)
	if t, err := time.Parse(time.RFC3339, repo.PushedAt); err == nil {
		pushed = t.UnixMilli()
	}
	visibility := repo.Visibility
	if visibility == "" {
		visibility = map[bool]string{true: "private", false: "public"}[repo.Private]
	}
	err = c.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpsertGitHubRepository(ctx, sqlc.UpsertGitHubRepositoryParams{
			RepoKey: key, FullName: repo.FullName, Description: repo.Description, Visibility: visibility,
			DefaultBranch: repo.DefaultBranch, IsFork: b2i(repo.Fork), ParentFullName: parent, IsArchived: b2i(repo.Archived || repo.Disabled),
			Stars: int64(repo.Stars), OpenIssues: int64(repo.OpenIssues), PushedAt: pushed, HtmlUrl: repo.HTMLURL,
			CanPush: b2i(repo.Permissions.Push), Access: string(AccessAccessible), RenamedTo: renamed, CheckedAt: now,
		})
	})
	return repo, AccessAccessible, db.Err(err)
}

func b2i(b bool) int64 {
	if b {
		return 1
	}
	return 0
}

// accessOf turns an API error into an access state; AccessUnknown when the
// error says nothing about the repository (not connected, quota).
func accessOf(err error) Access {
	switch core.CodeOf(err) {
	case core.CodeGitHubNotFound:
		return AccessNotFound
	case core.CodeGitHubForbidden:
		return AccessForbidden
	case core.CodeGitHubOrgRestricted:
		return AccessOrgRestricted
	case core.CodeGitHubOffline, core.CodeGitHubUnavailable:
		return AccessNetwork
	default:
		return AccessUnknown
	}
}

// BranchHead returns the commit of a branch on GitHub.
func (c *Client) BranchHead(ctx context.Context, p Priority, owner, name, branch string, force bool) (string, error) {
	path, err := repoPath(owner, name)
	if err != nil {
		return "", err
	}
	var b struct {
		Commit struct {
			SHA string `json:"sha"`
		} `json:"commit"`
	}
	if _, err := c.Get(ctx, p, path+"/branches/"+url.PathEscape(branch), TTLBranch, force, &b); err != nil {
		return "", err
	}
	return b.Commit.SHA, nil
}

// Comparison is the result of GET /compare.
type Comparison struct {
	Status   string `json:"status"` // identical, ahead, behind, diverged
	AheadBy  int    `json:"ahead_by"`
	BehindBy int    `json:"behind_by"`
}

// Compare compares two commits known to GitHub.
func (c *Client) Compare(ctx context.Context, p Priority, owner, name, base, head string) (Comparison, error) {
	path, err := repoPath(owner, name)
	if err != nil {
		return Comparison{}, err
	}
	for _, sha := range []string{base, head} {
		if !isSHA(sha) {
			return Comparison{}, core.E(core.CodeInvalidArgument, nil, "field", "sha")
		}
	}
	var out Comparison
	_, err = c.Get(ctx, p, path+"/compare/"+base+"..."+head+"?per_page=1", TTLRepository, false, &out)
	return out, err
}

func isSHA(s string) bool {
	if len(s) != 40 && len(s) != 64 {
		return false
	}
	for _, r := range s {
		if (r < '0' || r > '9') && (r < 'a' || r > 'f') {
			return false
		}
	}
	return true
}

// UserRepositories lists the repositories of the account and of its
// organisations (1 000 at most).
func (c *Client) UserRepositories(ctx context.Context, force bool) ([]Repository, error) {
	var list []Repository
	_, err := GetPages(ctx, c, PriorityView, "/user/repos?sort=pushed&affiliation=owner,collaborator,organization_member", TTLList, force, MaxPages, &list)
	return list, err
}

// Organization is an organisation of the account.
type Organization struct {
	Login     string `json:"login"`
	AvatarURL string `json:"avatar_url"`
}

// Organizations lists the organisations of the account.
func (c *Client) Organizations(ctx context.Context) ([]Organization, error) {
	var list []Organization
	_, err := GetPages(ctx, c, PriorityView, "/user/orgs", TTLList, false, 2, &list)
	return list, err
}

// NewRepository describes a repository to create on GitHub.
type NewRepository struct {
	Org         string // empty: the account
	Name        string
	Description string
	Private     bool
}

// CreateRepository creates an empty repository on GitHub.
func (c *Client) CreateRepository(ctx context.Context, r NewRepository) (Repository, error) {
	if err := ValidName(r.Name); err != nil {
		return Repository{}, err
	}
	path := "/user/repos"
	if r.Org != "" {
		if err := ValidName(r.Org); err != nil {
			return Repository{}, err
		}
		path = "/orgs/" + r.Org + "/repos"
	}
	if len(r.Description) > 350 {
		return Repository{}, core.E(core.CodeInvalidArgument, nil, "field", "description")
	}
	var out Repository
	err := c.Do(ctx, "POST", path, map[string]any{"name": r.Name, "description": r.Description, "private": r.Private}, &out)
	return out, err
}

// Fork forks a repository into the account (or an organisation) and waits
// until GitHub created it (a minute at most).
func (c *Client) Fork(ctx context.Context, owner, name, org string) (Repository, error) {
	path, err := repoPath(owner, name)
	if err != nil {
		return Repository{}, err
	}
	body := map[string]any{"default_branch_only": false}
	if org != "" {
		if err := ValidName(org); err != nil {
			return Repository{}, err
		}
		body["organization"] = org
	}
	var fork Repository
	if err := c.Do(ctx, "POST", path+"/forks", body, &fork); err != nil {
		return Repository{}, err
	}
	// The fork is created asynchronously.
	deadline := c.clock.Now().Add(time.Minute)
	for c.clock.Now().Before(deadline) {
		if _, err := c.Get(ctx, PriorityUser, "/repos/"+fork.FullName, 0, true, nil); err == nil {
			return fork, nil
		}
		select {
		case <-time.After(2 * time.Second):
		case <-ctx.Done():
			return Repository{}, core.AsAppError(context.Cause(ctx))
		}
	}
	return fork, nil
}

// MergeUpstream brings the commits of the parent into a branch of a fork.
func (c *Client) MergeUpstream(ctx context.Context, owner, name, branch string) error {
	path, err := repoPath(owner, name)
	if err != nil {
		return err
	}
	return c.Do(ctx, "POST", path+"/merge-upstream", map[string]string{"branch": branch}, nil)
}

// Collaborator is a person who can be credited as co-author.
type Collaborator struct {
	ID    int64  `json:"id"`
	Login string `json:"login"`
}

// NoReplyEmail is the private address GitHub accepts for a user.
func NoReplyEmail(id int64, login string) string {
	return fmt.Sprintf("%d+%s@users.noreply.github.com", id, login)
}

// Collaborators lists the collaborators of a repository (300 at most).
func (c *Client) Collaborators(ctx context.Context, owner, name string) ([]Collaborator, error) {
	path, err := repoPath(owner, name)
	if err != nil {
		return nil, err
	}
	var list []Collaborator
	_, err = GetPages(ctx, c, PriorityView, path+"/collaborators", TTLList, false, 3, &list)
	return list, err
}

// Email is an address of the account.
type Email struct {
	Email    string `json:"email"`
	Primary  bool   `json:"primary"`
	Verified bool   `json:"verified"`
}

// Emails lists the addresses of the account (scope user:email).
func (c *Client) Emails(ctx context.Context) ([]Email, error) {
	var list []Email
	_, err := c.Get(ctx, PriorityView, "/user/emails", TTLUser, false, &list)
	return list, err
}

// Template is a .gitignore or licence template.
type Template struct {
	Key  string
	Name string
	Body string
}

// GitignoreTemplate reads a .gitignore template ("Go", "Node"…).
func (c *Client) GitignoreTemplate(ctx context.Context, name string) (string, error) {
	if err := ValidName(name); err != nil {
		return "", err
	}
	var t struct {
		Source string `json:"source"`
	}
	_, err := c.Get(ctx, PriorityUser, "/gitignore/templates/"+name, 24*time.Hour, false, &t)
	return t.Source, err
}

// LicenseTemplate reads a licence text ("mit", "apache-2.0"…), with the
// year and name placeholders left for the caller.
func (c *Client) LicenseTemplate(ctx context.Context, key string) (string, error) {
	if err := ValidName(key); err != nil {
		return "", err
	}
	var t struct {
		Body string `json:"body"`
	}
	_, err := c.Get(ctx, PriorityUser, "/licenses/"+key, 24*time.Hour, false, &t)
	return t.Body, err
}
