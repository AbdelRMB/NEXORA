package app

import (
	"context"
	"database/sql"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
)

// EventGitHubRepositoriesChanged is published when what is known of the
// GitHub repositories changed. Payload: GitHubRepositoriesChanged.
const EventGitHubRepositoriesChanged core.EventName = "github.repositoriesChanged"

// GitHubRepositoriesChanged is the payload of EventGitHubRepositoriesChanged.
type GitHubRepositoriesChanged struct {
	ProjectIDs []string `json:"projectIds"`
}

// JobKindGitHubSync is the kind of the job that refreshes every repository.
const JobKindGitHubSync = "github.sync"

// verifiedFor is how long a verification on GitHub stays "recent".
const verifiedFor = time.Hour

// GitHubService connects the GitHub account and reads what GitHub knows
// of the repositories found on the computer.
type GitHubService struct {
	auth      *github.Auth
	client    *github.Client
	db        *db.DB
	bus       *core.Bus
	clock     core.Clock
	jobs      *jobs.Manager
	statuses  *git.Statuses
	discovery *discovery.Service
	logger    *slog.Logger
}

// GitHubDeps are the collaborators of GitHubService.
type GitHubDeps struct {
	Auth      *github.Auth
	Client    *github.Client
	DB        *db.DB
	Bus       *core.Bus
	Clock     core.Clock
	Jobs      *jobs.Manager
	Statuses  *git.Statuses
	Discovery *discovery.Service
}

// NewGitHubService returns a ready-to-bind GitHubService.
func NewGitHubService(d GitHubDeps, logger *slog.Logger) *GitHubService {
	return &GitHubService{
		auth: d.Auth, client: d.Client, db: d.DB, bus: d.Bus, clock: d.Clock, jobs: d.Jobs, statuses: d.Statuses,
		discovery: d.Discovery, logger: core.ModuleLogger(logger, "github"),
	}
}

func (s *GitHubService) ready() error {
	if s.auth == nil || s.client == nil {
		return core.E(core.CodeGitHubNotConnected, nil)
	}
	return nil
}

func toAccount(a *github.Account) *dto.GitHubAccount {
	if a == nil {
		return nil
	}
	scopes := a.Scopes
	if scopes == nil {
		scopes = []string{}
	}
	return &dto.GitHubAccount{
		ID: a.ID, Login: a.Login, Name: a.Name, AvatarURL: a.AvatarURL, Scopes: scopes, Method: a.Method,
		Status: a.Status, CheckedAt: core.UnixMilli(a.CheckedAt),
	}
}

// Status tells whether an account is connected, whether GitHub is
// reachable and what remains of the quota. It never fails on the network.
func (s *GitHubService) Status(ctx context.Context) (dto.GitHubStatus, error) {
	return invoke(ctx, s.logger, "GitHubService.Status", func(ctx context.Context) (dto.GitHubStatus, error) {
		out := dto.GitHubStatus{BaseScopes: github.BaseScopes, ExtraScopes: github.ExtraScopes, Online: true}
		if s.ready() != nil {
			return out, nil
		}
		acc, err := s.auth.Account(ctx)
		if err != nil {
			return out, err
		}
		r := s.client.Rate()
		out.Account, out.DeviceFlow, out.Online = toAccount(acc), s.auth.DeviceFlowAvailable(), s.client.Online()
		out.Rate = dto.GitHubRate{Limit: r.Limit, Remaining: r.Remaining, Reset: r.Reset, PausedUntil: r.PausedUntil}
		return out, nil
	})
}

// LoginWithToken connects with a personal access token. The token goes to
// the system vault and never comes back to the interface.
func (s *GitHubService) LoginWithToken(ctx context.Context, token string) (dto.GitHubAccount, error) {
	return invoke(ctx, s.logger, "GitHubService.LoginWithToken", func(ctx context.Context) (dto.GitHubAccount, error) {
		if err := s.ready(); err != nil {
			return dto.GitHubAccount{}, err
		}
		acc, err := s.auth.LoginWithToken(ctx, token)
		if err != nil {
			return dto.GitHubAccount{}, err
		}
		s.afterLogin() //nolint:contextcheck // background job
		return *toAccount(&acc), nil
	})
}

// DeviceStart starts the device flow: the user enters the code on GitHub.
// extraScopes are asked for besides the base scopes (a feature needs them).
func (s *GitHubService) DeviceStart(ctx context.Context, extraScopes []string) (dto.GitHubDevice, error) {
	return invoke(ctx, s.logger, "GitHubService.DeviceStart", func(ctx context.Context) (dto.GitHubDevice, error) {
		if err := s.ready(); err != nil {
			return dto.GitHubDevice{}, err
		}
		d, err := s.auth.DeviceStart(ctx, extraScopes)
		if err != nil {
			return dto.GitHubDevice{}, err
		}
		return dto.GitHubDevice{ID: d.ID, UserCode: d.UserCode, VerificationURI: d.VerificationURI, ExpiresAt: core.UnixMilli(d.ExpiresAt)}, nil
	})
}

// DeviceWait waits for the approval of a device flow and connects.
func (s *GitHubService) DeviceWait(ctx context.Context, id string) (dto.GitHubAccount, error) {
	return invoke(ctx, s.logger, "GitHubService.DeviceWait", func(ctx context.Context) (dto.GitHubAccount, error) {
		if err := s.ready(); err != nil {
			return dto.GitHubAccount{}, err
		}
		acc, err := s.auth.DeviceWait(ctx, id)
		if err != nil {
			return dto.GitHubAccount{}, err
		}
		s.afterLogin() //nolint:contextcheck // background job
		return *toAccount(&acc), nil
	})
}

// DeviceCancel stops a device flow.
func (s *GitHubService) DeviceCancel(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "GitHubService.DeviceCancel", func(context.Context) error {
		if err := s.ready(); err != nil {
			return err
		}
		s.auth.DeviceCancel(id)
		return nil
	})
}

// Logout disconnects: token, account and cache are removed.
func (s *GitHubService) Logout(ctx context.Context) error {
	return invokeErr(ctx, s.logger, "GitHubService.Logout", func(ctx context.Context) error {
		if err := s.ready(); err != nil {
			return err
		}
		if err := s.auth.Logout(ctx); err != nil {
			return err
		}
		s.bus.Publish(ctx, EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{})
		return nil
	})
}

// afterLogin checks every repository in the background.
func (s *GitHubService) afterLogin() {
	if _, err := s.startSync(); err != nil {
		s.logger.Info("GitHub repositories not refreshed", slog.Any("error", err))
	}
}

// remoteRow is one GitHub remote of a project.
type remoteRow = sqlc.ListGitHubRemotesRow

// githubRemote tells whether a remote is a GitHub repository, directly or
// through an SSH alias, and returns its owner and name.
func githubRemote(r remoteRow) (owner, name string, ok bool) {
	if r.Owner == "" || r.RepoName == "" || strings.Contains(r.Owner, "/") {
		return "", "", false
	}
	if r.Provider == "github" {
		return r.Owner, r.RepoName, true
	}
	switch r.AliasHostname {
	case "github.com", "ssh.github.com":
		return r.Owner, r.RepoName, true
	}
	return "", "", false
}

// primaryRemote picks origin, else the remote of the upstream branch, else
// the first GitHub remote.
func primaryRemote(rows []remoteRow) (remoteRow, bool) {
	var gh []remoteRow
	for _, r := range rows {
		if _, _, ok := githubRemote(r); ok {
			gh = append(gh, r)
		}
	}
	if len(gh) == 0 {
		return remoteRow{}, false
	}
	if i := slices.IndexFunc(gh, func(r remoteRow) bool { return r.RemoteName == "origin" }); i >= 0 {
		return gh[i], true
	}
	if up, _, ok := strings.Cut(gh[0].Upstream, "/"); ok {
		if i := slices.IndexFunc(gh, func(r remoteRow) bool { return r.RemoteName == up }); i >= 0 {
			return gh[i], true
		}
	}
	return gh[0], true
}

// Repositories lists the local repositories linked to GitHub with what
// GitHub said of them and their sync state.
func (s *GitHubService) Repositories(ctx context.Context) (dto.GitHubRepositories, error) {
	return invoke(ctx, s.logger, "GitHubService.Repositories", func(ctx context.Context) (dto.GitHubRepositories, error) {
		out := dto.GitHubRepositories{Items: []dto.GitHubRepo{}}
		if s.db == nil {
			return out, nil
		}
		items, err := s.repositories(ctx)
		if err != nil {
			return out, err
		}
		out.Items = items
		n, err := s.db.Read().CountLocalOnlyRepositories(ctx)
		if err != nil {
			return out, db.Err(err)
		}
		out.LocalOnly = n
		if s.auth != nil {
			acc, err := s.auth.Account(ctx)
			if err != nil {
				return out, err
			}
			out.Connected = acc != nil && acc.Status == "connected"
		}
		return out, nil
	})
}

func (s *GitHubService) repositories(ctx context.Context) ([]dto.GitHubRepo, error) {
	rows, err := s.db.Read().ListGitHubRemotes(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	cacheRows, err := s.db.Read().ListGitHubRepositoryCache(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	cache := make(map[string]sqlc.GithubRepository, len(cacheRows))
	for _, c := range cacheRows {
		cache[c.RepoKey] = c
	}
	byProject := map[string][]remoteRow{}
	var order []string
	for _, r := range rows {
		if _, ok := byProject[r.ProjectID]; !ok {
			order = append(order, r.ProjectID)
		}
		byProject[r.ProjectID] = append(byProject[r.ProjectID], r)
	}
	items := make([]dto.GitHubRepo, 0, len(order))
	clones := map[string]int{}
	now := s.clock.Now()
	for _, id := range order {
		primary, ok := primaryRemote(byProject[id])
		if !ok {
			continue
		}
		owner, name, _ := githubRemote(primary)
		key := github.Key(owner, name)
		clones[key]++
		items = append(items, s.repoItem(primary, owner, name, cache[key], now))
	}
	for i := range items {
		items[i].Clones = clones[github.Key(items[i].Owner, items[i].Name)]
	}
	return items, nil
}

func (s *GitHubService) repoItem(r remoteRow, owner, name string, c sqlc.GithubRepository, now time.Time) dto.GitHubRepo {
	title := r.Name
	if r.DisplayName.Valid && r.DisplayName.String != "" {
		title = r.DisplayName.String
	}
	item := dto.GitHubRepo{
		ProjectID: r.ProjectID, Title: title, Path: r.Path, VolumeID: r.VolumeID.String, ProjectStatus: r.ProjectStatus,
		Owner: owner, Name: name, Remote: r.RemoteName, RemoteURL: r.FetchUrl, FullName: owner + "/" + name,
		Branch: r.HeadBranch, Upstream: r.Upstream, Detached: r.IsDetached == 1,
		Ahead: r.Ahead.Int64, Behind: r.Behind.Int64, HasAheadBehind: r.Ahead.Valid && r.Behind.Valid,
		Changes:      r.StagedCount + r.UnstagedCount + r.UntrackedCount + r.ConflictCount,
		LastCommitAt: r.LastCommitAt.Int64, LastCommitSubject: r.LastCommitSubject,
		Level: 2, Access: string(github.AccessUnknown),
	}
	if fi, err := os.Stat(filepath.Join(r.GitDir, "FETCH_HEAD")); err == nil {
		item.FetchedAt = core.UnixMilli(fi.ModTime())
	}
	if c.RepoKey != "" {
		item.Access, item.CheckedAt = c.Access, c.CheckedAt
		if c.FullName != "" {
			item.FullName = c.FullName
		}
		item.Description, item.Visibility, item.DefaultBranch = c.Description, c.Visibility, c.DefaultBranch
		item.Fork, item.Parent, item.Archived = c.IsFork == 1, c.ParentFullName, c.IsArchived == 1
		item.Stars, item.CanPush, item.RenamedTo, item.HTMLURL, item.PushedAt = c.Stars, c.CanPush == 1, c.RenamedTo, c.HtmlUrl, c.PushedAt
		switch {
		case c.Access == string(github.AccessAccessible) && c.IsArchived == 1:
			item.Level, item.Access = 4, "archived"
		case c.Access == string(github.AccessAccessible):
			item.Level = 3
		case c.Access == string(github.AccessUnknown):
		default:
			item.Level = 4
		}
	}
	item.Sync, item.SyncSource = syncState(item, c, now)
	if item.SyncSource == "github" {
		item.VerifiedAt = c.VerifiedAt
		item.RemoteChanged = item.Sync == "REMOTE_CHANGED_SINCE_FETCH"
		item.RemoteBehind = c.CompareBehind.Int64
	}
	return item
}

// syncState computes the sync state and its source. A repository is
// never SYNCED without an upstream and a recent verification on GitHub.
func syncState(item dto.GitHubRepo, c sqlc.GithubRepository, now time.Time) (string, string) {
	if item.Detached {
		return "DETACHED", "fetch"
	}
	if item.Upstream == "" {
		return "NO_UPSTREAM", "fetch"
	}
	_, branch, _ := strings.Cut(item.Upstream, "/")
	verified := c.VerifiedAt > 0 && now.Sub(time.UnixMilli(c.VerifiedAt)) < verifiedFor && c.RemoteBranch == branch && c.RemoteSha != ""
	switch {
	case verified && c.TrackingSha != c.RemoteSha:
		return "REMOTE_CHANGED_SINCE_FETCH", "github"
	case item.Ahead > 0 && item.Behind > 0:
		return "DIVERGED", sourceOf(verified)
	case item.Ahead > 0:
		return "AHEAD", sourceOf(verified)
	case item.Behind > 0:
		return "BEHIND", sourceOf(verified)
	case verified:
		return "SYNCED", "github"
	default:
		return "UNKNOWN", "fetch"
	}
}

func sourceOf(verified bool) string {
	if verified {
		return "github"
	}
	return "fetch"
}

// Refresh reads a project's repository on GitHub now.
func (s *GitHubService) Refresh(ctx context.Context, projectID string) (dto.GitHubRepo, error) {
	return invoke(ctx, s.logger, "GitHubService.Refresh", func(ctx context.Context) (dto.GitHubRepo, error) {
		if err := s.ready(); err != nil {
			return dto.GitHubRepo{}, err
		}
		if _, err := core.ParseID(projectID); err != nil {
			return dto.GitHubRepo{}, err
		}
		item, err := s.project(ctx, projectID)
		if err != nil {
			return dto.GitHubRepo{}, err
		}
		if err := s.refreshOne(ctx, github.PriorityUser, item, true); err != nil && core.CodeOf(err) != core.CodeGitHubNotFound &&
			core.CodeOf(err) != core.CodeGitHubForbidden && core.CodeOf(err) != core.CodeGitHubOrgRestricted {
			return dto.GitHubRepo{}, err
		}
		s.bus.Publish(ctx, EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: []string{projectID}})
		return s.project(ctx, projectID)
	})
}

// Project returns what is known on GitHub of a project's repository.
func (s *GitHubService) Project(ctx context.Context, projectID string) (dto.GitHubRepo, error) {
	return invoke(ctx, s.logger, "GitHubService.Project", func(ctx context.Context) (dto.GitHubRepo, error) {
		if _, err := core.ParseID(projectID); err != nil {
			return dto.GitHubRepo{}, err
		}
		return s.project(ctx, projectID)
	})
}

func (s *GitHubService) project(ctx context.Context, projectID string) (dto.GitHubRepo, error) {
	items, err := s.repositories(ctx)
	if err != nil {
		return dto.GitHubRepo{}, err
	}
	for _, it := range items {
		if it.ProjectID == projectID {
			return it, nil
		}
	}
	return dto.GitHubRepo{}, core.E(core.CodeNotFound, nil)
}

// refreshOne reads the metadata of a repository and verifies the tracked
// branch against GitHub.
func (s *GitHubService) refreshOne(ctx context.Context, p github.Priority, item dto.GitHubRepo, force bool) error {
	_, access, err := s.client.Repository(ctx, p, item.Owner, item.Name, force)
	if err != nil || access != github.AccessAccessible {
		return err
	}
	remote, branch, ok := strings.Cut(item.Upstream, "/")
	if !ok || remote != item.Remote || item.Detached {
		return nil
	}
	remoteSHA, err := s.client.BranchHead(ctx, p, item.Owner, item.Name, branch, force)
	if err != nil {
		if core.CodeOf(err) == core.CodeGitHubNotFound {
			return nil // the branch was deleted on GitHub
		}
		return err
	}
	tracking := ""
	if s.statuses != nil {
		if dir, derr := s.statuses.Dir(ctx, item.ProjectID); derr == nil {
			tracking, _ = s.statuses.Git().HeadOf(ctx, dir, "refs/remotes/"+item.Upstream)
		}
	}
	var ahead, behind sql.NullInt64
	if tracking != "" && tracking != remoteSHA {
		if cmp, err := s.client.Compare(ctx, p, item.Owner, item.Name, tracking, remoteSHA); err == nil {
			ahead, behind = nullInt(int64(cmp.BehindBy)), nullInt(int64(cmp.AheadBy))
		}
	}
	return db.Err(s.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetGitHubVerification(ctx, sqlc.SetGitHubVerificationParams{
			RemoteBranch: branch, RemoteSha: remoteSHA, TrackingSha: tracking, CompareAhead: ahead, CompareBehind: behind,
			VerifiedAt: s.clock.Now().UnixMilli(), RepoKey: github.Key(item.Owner, item.Name),
		})
	}))
}

// RefreshAll reads every repository on GitHub in a background job and
// returns its ID. It never runs git fetch.
func (s *GitHubService) RefreshAll(ctx context.Context) (string, error) {
	return invoke(ctx, s.logger, "GitHubService.RefreshAll", func(context.Context) (string, error) {
		if err := s.ready(); err != nil {
			return "", err
		}
		return s.startSync() //nolint:contextcheck // background job
	})
}

func (s *GitHubService) startSync() (string, error) {
	id, err := s.jobs.Submit(jobs.Spec{
		Kind: JobKindGitHubSync, Target: "all", Priority: jobs.PriorityLow,
		Run: func(ctx context.Context, j *jobs.Job) error { return s.syncAll(ctx, j) },
	})
	if core.CodeOf(err) == core.CodeJobAlreadyRunning {
		for _, job := range s.jobs.List() {
			if job.Kind == JobKindGitHubSync {
				return job.ID.String(), nil
			}
		}
	}
	if err != nil {
		return "", err
	}
	return id.String(), nil
}

// syncAll refreshes the repositories, 4 at a time through the client.
func (s *GitHubService) syncAll(ctx context.Context, j *jobs.Job) error {
	if acc, err := s.auth.Account(ctx); err != nil || acc == nil || acc.Status != "connected" {
		return err
	}
	items, err := s.repositories(ctx)
	if err != nil {
		return err
	}
	var (
		wg   sync.WaitGroup
		mu   sync.Mutex
		done int64
		ids  []string
	)
	sem := make(chan struct{}, 4)
	for _, item := range items {
		if ctx.Err() != nil {
			break
		}
		sem <- struct{}{}
		wg.Go(func() {
			defer func() { <-sem }()
			if err := s.refreshOne(ctx, github.PriorityBackground, item, false); err != nil {
				s.logger.Debug("repository not refreshed", slog.String("project", item.ProjectID), slog.Any("error", err))
			}
			mu.Lock()
			done++
			ids = append(ids, item.ProjectID)
			if j != nil {
				j.Progress(done, int64(len(items)), "", "")
			}
			mu.Unlock()
		})
	}
	wg.Wait()
	s.bus.Publish(context.WithoutCancel(ctx), EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: ids})
	return ctx.Err()
}

func nullInt(v int64) sql.NullInt64 { return sql.NullInt64{Int64: v, Valid: true} }

// UserRepositories lists the repositories of the account and of its
// organisations, for a clone.
func (s *GitHubService) UserRepositories(ctx context.Context, force bool) ([]dto.GitHubRemoteRepo, error) {
	return invoke(ctx, s.logger, "GitHubService.UserRepositories", func(ctx context.Context) ([]dto.GitHubRemoteRepo, error) {
		if err := s.ready(); err != nil {
			return nil, err
		}
		list, err := s.client.UserRepositories(ctx, force)
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitHubRemoteRepo, 0, len(list))
		for _, r := range list {
			out = append(out, dto.GitHubRemoteRepo{
				FullName: r.FullName, Description: r.Description, Private: r.Private, Fork: r.Fork,
				CloneURL: r.CloneURL, SSHURL: r.SSHURL, PushedAt: r.PushedAt,
			})
		}
		return out, nil
	})
}

// Organizations lists the organisations of the account.
func (s *GitHubService) Organizations(ctx context.Context) ([]dto.GitHubOrg, error) {
	return invoke(ctx, s.logger, "GitHubService.Organizations", func(ctx context.Context) ([]dto.GitHubOrg, error) {
		if err := s.ready(); err != nil {
			return nil, err
		}
		list, err := s.client.Organizations(ctx)
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitHubOrg, 0, len(list))
		for _, o := range list {
			out = append(out, dto.GitHubOrg{Login: o.Login, AvatarURL: o.AvatarURL})
		}
		return out, nil
	})
}

// Collaborators lists the people who can be credited as co-authors of a
// commit, with their GitHub private address.
func (s *GitHubService) Collaborators(ctx context.Context, projectID string) ([]dto.GitHubCollaborator, error) {
	return invoke(ctx, s.logger, "GitHubService.Collaborators", func(ctx context.Context) ([]dto.GitHubCollaborator, error) {
		if err := s.ready(); err != nil {
			return nil, err
		}
		item, err := s.project(ctx, projectID)
		if err != nil {
			return nil, err
		}
		list, err := s.client.Collaborators(ctx, item.Owner, item.Name)
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitHubCollaborator, 0, len(list))
		for _, c := range list {
			out = append(out, dto.GitHubCollaborator{Login: c.Login, Email: github.NoReplyEmail(c.ID, c.Login)})
		}
		return out, nil
	})
}

// Attribution tells whether the commits of a repository will be credited
// to the connected account (the e-mail of the Git identity is one of its
// addresses, or its private address).
func (s *GitHubService) Attribution(ctx context.Context, projectID string) (dto.GitHubAttribution, error) {
	return invoke(ctx, s.logger, "GitHubService.Attribution", func(ctx context.Context) (dto.GitHubAttribution, error) {
		out := dto.GitHubAttribution{AccountEmails: []string{}}
		if _, err := core.ParseID(projectID); err != nil {
			return out, err
		}
		dir, err := s.statuses.Dir(ctx, projectID)
		if err != nil {
			return out, err
		}
		id, err := s.statuses.Git().ReadIdentity(ctx, dir)
		if err != nil {
			return out, err
		}
		out.IdentityEmail = id.Email
		if s.ready() != nil {
			return out, nil
		}
		acc, err := s.auth.Account(ctx)
		if err != nil || acc == nil {
			return out, err
		}
		out.Connected = true
		accountID, _ := strconv.ParseInt(acc.ID, 10, 64)
		out.NoReply = github.NoReplyEmail(accountID, acc.Login)
		if emails, err := s.client.Emails(ctx); err == nil {
			for _, e := range emails {
				if e.Verified {
					out.AccountEmails = append(out.AccountEmails, e.Email)
				}
			}
		}
		lower := strings.ToLower(id.Email)
		out.Matches = lower == strings.ToLower(out.NoReply) || strings.HasSuffix(lower, "+"+strings.ToLower(acc.Login)+"@users.noreply.github.com") ||
			slices.ContainsFunc(out.AccountEmails, func(e string) bool { return strings.EqualFold(e, id.Email) })
		return out, nil
	})
}
