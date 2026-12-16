package app

import (
	"context"
	"encoding/base64"
	"net/http"
	"os"
	"path"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/settings"
)

// Events of the Git operations.
const (
	// EventGitCommitCreated: a commit was recorded. Payload: GitCommitCreated.
	EventGitCommitCreated core.EventName = "git.commitCreated"
	// EventGitOperationCompleted: a write operation ended, successfully or
	// not. Payload: GitOperationCompleted.
	EventGitOperationCompleted core.EventName = "git.operationCompleted"
)

// GitCommitCreated is the payload of EventGitCommitCreated.
type GitCommitCreated struct {
	ProjectID string `json:"projectId"`
	Hash      string `json:"hash"`
	Subject   string `json:"subject"`
}

// GitOperationCompleted is the payload of EventGitOperationCompleted.
type GitOperationCompleted struct {
	ProjectID string `json:"projectId"`
	// Operation: stage, unstage, discard, commit, fetch, pull, push,
	// switch, branch, stash…
	Operation string `json:"operation"`
	OK        bool   `json:"ok"`
	Code      string `json:"code"` // error code when OK is false
}

// gitDeps are the collaborators of the Git operations, set by NewRuntime.
type gitDeps struct {
	bus       *core.Bus
	discovery *discovery.Service
	projects  *projects.Repository
	settings  *settings.Registry
	queue     *git.Queue
	// backupDir keeps a copy of the files whose changes are discarded.
	backupDir string
}

// sizeCache keeps the size of repositories for a while: counting the
// tracked files of a large repository is not free.
type sizeCache struct {
	mu    sync.Mutex
	sizes map[string]sizeEntry
}

type sizeEntry struct {
	size git.Size
	at   time.Time
}

const sizeTTL = 10 * time.Minute

// Bounds of the bound methods.
const (
	maxVisibleRequests = 500
	largeStagedFile    = 5 << 20
	maxWarnings        = 50
)

func (s *GitService) git() *git.Git { return s.statuses.Git() }

// dir resolves a project's repository folder.
func (s *GitService) dir(ctx context.Context, projectID string) (string, error) {
	if _, err := core.ParseID(projectID); err != nil {
		return "", err
	}
	return s.statuses.Dir(ctx, projectID)
}

// read runs a read on a project's repository.
func gitRead[T any](ctx context.Context, s *GitService, name, projectID string, fn func(context.Context, string) (T, error)) (T, error) {
	return invoke(ctx, s.logger, name, func(ctx context.Context) (T, error) {
		dir, err := s.dir(ctx, projectID)
		if err != nil {
			var zero T
			return zero, err
		}
		return fn(ctx, dir)
	})
}

// change runs a write, announces its end and reads the status again.
func (s *GitService) change(ctx context.Context, name, projectID, operation string, fn func(context.Context, string) error) error {
	return invokeErr(ctx, s.logger, name, func(ctx context.Context) error {
		dir, err := s.dir(ctx, projectID)
		if err != nil {
			return err
		}
		err = fn(ctx, dir)
		s.completed(context.WithoutCancel(ctx), projectID, operation, err)
		return err
	})
}

func (s *GitService) completed(ctx context.Context, projectID, operation string, err error) {
	code := core.CodeOf(err)
	if code == core.CodeCancelled {
		return
	}
	if s.deps != nil {
		s.deps.bus.Publish(ctx, EventGitOperationCompleted, GitOperationCompleted{
			ProjectID: projectID, Operation: operation, OK: err == nil, Code: string(code),
		})
	}
	if _, rerr := s.statuses.Read(ctx, projectID); rerr != nil {
		s.logger.Debug("status not read after an operation", "error", rerr)
	}
}

// network runs an operation that talks to a remote in a job (visible,
// cancellable, with the progress git prints) and waits for it.
func (s *GitService) network(ctx context.Context, name, projectID, operation string,
	fn func(ctx context.Context, dir string, progress func(string)) error,
) error {
	return s.change(ctx, name, projectID, operation, func(ctx context.Context, dir string) error {
		done := make(chan error, 1)
		// The job gets its own context from the manager; this call waits.
		_, err := s.jobs.Submit(jobs.Spec{ //nolint:contextcheck // background job
			Kind: "git." + operation, Target: projectID, Priority: jobs.PriorityHigh,
			Run: func(jctx context.Context, j *jobs.Job) error {
				err := fn(jctx, dir, func(line string) { j.Progress(0, 0, operation, line) })
				done <- err
				return err
			},
		})
		if err != nil {
			return err
		}
		select {
		case err := <-done:
			return err
		case <-ctx.Done():
			return core.AsAppError(context.Cause(ctx))
		}
	})
}

// Details reads what the Git view shows besides the changed files.
func (s *GitService) Details(ctx context.Context, projectID string) (dto.GitDetails, error) {
	return gitRead(ctx, s, "GitService.Details", projectID, func(ctx context.Context, dir string) (dto.GitDetails, error) {
		status, err := s.statuses.Read(ctx, projectID)
		if err != nil {
			return dto.GitDetails{}, err
		}
		g := s.git()
		out := dto.GitDetails{Status: toGitStatus(status), Remotes: []dto.GitRemote{}}
		state, err := g.ReadState(ctx, dir)
		if err != nil {
			return dto.GitDetails{}, err
		}
		out.Operation = string(state.Operation)
		if !state.FetchedAt.IsZero() {
			out.FetchedAt = core.UnixMilli(state.FetchedAt)
		}
		if last, ok, err := g.LastCommit(ctx, dir); err == nil && ok {
			c := toGitCommit(last)
			out.LastCommit = &c
		}
		if id, err := g.ReadIdentity(ctx, dir); err == nil {
			out.IdentityName, out.IdentityEmail = id.Name, id.Email
		}
		if remotes, err := g.Remotes(ctx, dir); err == nil {
			for _, r := range remotes {
				out.Remotes = append(out.Remotes, dto.GitRemote{Name: r.Name, FetchURL: r.FetchURL, PushURL: r.PushURL})
			}
			if s.deps != nil {
				if _, err := s.deps.discovery.SyncRemotes(ctx, projectID, remotes); err != nil {
					s.logger.Debug("remotes not saved", "error", err)
				}
			}
		}
		out.Protected = s.protected(status.Head.Branch)
		size := s.size(ctx, projectID, dir)
		out.TrackedFiles, out.GitBytes, out.Large = size.TrackedFiles, size.GitBytes, size.Large()
		return out, nil
	})
}

func (s *GitService) size(ctx context.Context, projectID, dir string) git.Size {
	s.sizes.mu.Lock()
	e, ok := s.sizes.sizes[projectID]
	s.sizes.mu.Unlock()
	if ok && time.Since(e.at) < sizeTTL {
		return e.size
	}
	size, err := s.git().ReadSize(ctx, dir)
	if err != nil {
		return git.Size{}
	}
	s.sizes.mu.Lock()
	if s.sizes.sizes == nil {
		s.sizes.sizes = map[string]sizeEntry{}
	}
	s.sizes.sizes[projectID] = sizeEntry{size: size, at: time.Now()}
	s.sizes.mu.Unlock()
	return size
}

// protected reports whether branch is listed in git.protectedBranches.
func (s *GitService) protected(branch string) bool {
	if s.deps == nil || branch == "" {
		return false
	}
	for name := range strings.SplitSeq(settings.Get[string](s.deps.settings, settings.KeyGitProtectedBranches), ",") {
		if strings.TrimSpace(name) == branch {
			return true
		}
	}
	return false
}

// RequestStatuses asks for the status of the projects shown on the screen,
// before the others.
func (s *GitService) RequestStatuses(ctx context.Context, projectIDs []string) error {
	return invokeErr(ctx, s.logger, "GitService.RequestStatuses", func(context.Context) error {
		if len(projectIDs) > maxVisibleRequests {
			return core.E(core.CodeInvalidArgument, nil, "field", "projectIds")
		}
		for _, id := range projectIDs {
			if _, err := core.ParseID(id); err != nil {
				return err
			}
		}
		if s.deps != nil && s.deps.queue != nil {
			s.deps.queue.Request(git.PriorityVisible, projectIDs...)
		}
		return nil
	})
}

// Diff reads the diff of a changed file.
func (s *GitService) Diff(ctx context.Context, projectID string, req dto.GitDiffRequest) (dto.GitDiff, error) {
	return gitRead(ctx, s, "GitService.Diff", projectID, func(ctx context.Context, dir string) (dto.GitDiff, error) {
		o := git.DiffOptions{Path: req.Path, IgnoreWhitespace: req.IgnoreWhitespace, Full: req.Full}
		switch req.Side {
		case "staged":
			o.Staged = true
		case "untracked":
			o.Untracked = true
		case "unstaged":
		default:
			return dto.GitDiff{}, core.E(core.CodeInvalidArgument, nil, "field", "side")
		}
		d, err := s.git().FileDiff(ctx, dir, o)
		if err != nil {
			return dto.GitDiff{}, err
		}
		return dto.GitDiff{File: toFileDiff(d.File), TooLarge: d.TooLarge, Size: d.Size}, nil
	})
}

// imageTypes are the extensions previewed as images. SVG is left out: it
// is a document, not a picture.
var imageTypes = map[string]bool{".png": true, ".jpg": true, ".jpeg": true, ".gif": true, ".webp": true, ".bmp": true, ".ico": true, ".avif": true}

// Images reads the two versions of a changed image.
func (s *GitService) Images(ctx context.Context, projectID, filePath string, staged bool) (dto.GitImages, error) {
	return gitRead(ctx, s, "GitService.Images", projectID, func(ctx context.Context, dir string) (dto.GitImages, error) {
		if !imageTypes[strings.ToLower(path.Ext(strings.ReplaceAll(filePath, `\`, "/")))] {
			return dto.GitImages{}, core.E(core.CodeInvalidArgument, nil, "field", "path")
		}
		before, after, err := s.git().FileVersions(ctx, dir, filePath, staged)
		if err != nil {
			return dto.GitImages{}, err
		}
		return dto.GitImages{Before: dataURL(before), After: dataURL(after)}, nil
	})
}

// dataURL encodes an image, "" when the bytes are not a known image.
func dataURL(b []byte) string {
	if len(b) == 0 {
		return ""
	}
	mime := http.DetectContentType(b)
	if !strings.HasPrefix(mime, "image/") || strings.Contains(mime, "svg") {
		return ""
	}
	return "data:" + mime + ";base64," + base64.StdEncoding.EncodeToString(b)
}

// Stage adds files to the index.
func (s *GitService) Stage(ctx context.Context, projectID string, paths []string) error {
	return s.change(ctx, "GitService.Stage", projectID, "stage", func(ctx context.Context, dir string) error {
		return s.git().Stage(ctx, dir, paths)
	})
}

// StageAll adds every change to the index.
func (s *GitService) StageAll(ctx context.Context, projectID string) error {
	return s.change(ctx, "GitService.StageAll", projectID, "stage", func(ctx context.Context, dir string) error {
		return s.git().StageAll(ctx, dir)
	})
}

// Unstage removes files from the index.
func (s *GitService) Unstage(ctx context.Context, projectID string, paths []string) error {
	return s.change(ctx, "GitService.Unstage", projectID, "unstage", func(ctx context.Context, dir string) error {
		return s.git().Unstage(ctx, dir, paths)
	})
}

// Discard throws away the changes of tracked files and moves untracked
// files to the recycle bin (deleted only with permanent, when there is no
// recycle bin). The interface asks for a confirmation first.
func (s *GitService) Discard(ctx context.Context, projectID string, tracked, untracked []string, permanent bool) error {
	return s.change(ctx, "GitService.Discard", projectID, "discard", func(ctx context.Context, dir string) error {
		if err := s.backup(dir, tracked); err != nil {
			return err
		}
		return s.git().Discard(ctx, dir, tracked, untracked, permanent)
	})
}

// Commit records the staged changes and returns the new commit.
func (s *GitService) Commit(ctx context.Context, projectID, message string, amend bool) (string, error) {
	var hash string
	err := s.change(ctx, "GitService.Commit", projectID, "commit", func(ctx context.Context, dir string) error {
		h, err := s.git().Commit(ctx, dir, message, amend)
		hash = h
		return err
	})
	if err != nil {
		return "", err
	}
	subject, _, _ := strings.Cut(strings.TrimSpace(message), "\n")
	if len(subject) > 200 {
		subject = strings.ToValidUTF8(subject[:200], "")
	}
	if s.deps != nil {
		ctx := context.WithoutCancel(ctx)
		s.deps.bus.Publish(ctx, EventGitCommitCreated, GitCommitCreated{ProjectID: projectID, Hash: hash, Subject: subject})
		if s.deps.projects != nil {
			if err := s.deps.projects.RecordActivity(ctx, projectID, projects.ActivityCommit, map[string]string{
				"hash": shortHash(hash), "subject": subject,
			}); err != nil {
				s.logger.Debug("commit activity not recorded", "error", err)
			}
		}
	}
	return hash, nil
}

func shortHash(h string) string {
	if len(h) > 7 {
		return h[:7]
	}
	return h
}

// secretNames are file names that usually hold credentials.
var secretNames = map[string]bool{
	".env": true, "id_rsa": true, "id_dsa": true, "id_ecdsa": true, "id_ed25519": true,
	"credentials.json": true, ".npmrc": true, ".pypirc": true, ".netrc": true, "_netrc": true,
}

var secretExtensions = map[string]bool{".pem": true, ".key": true, ".p12": true, ".pfx": true, ".jks": true, ".keystore": true, ".ppk": true}

// likelySecret reports whether a staged file probably holds credentials.
func likelySecret(p string) bool {
	base := strings.ToLower(path.Base(strings.ReplaceAll(p, `\`, "/")))
	if secretNames[base] || secretExtensions[path.Ext(base)] {
		return true
	}
	if rest, ok := strings.CutPrefix(base, ".env."); ok {
		return rest != "example" && rest != "sample" && rest != "template" && rest != "dist"
	}
	return false
}

// CommitWarnings lists the staged files worth a second look: likely
// credentials and large files.
func (s *GitService) CommitWarnings(ctx context.Context, projectID string) ([]dto.GitWarning, error) {
	return gitRead(ctx, s, "GitService.CommitWarnings", projectID, func(ctx context.Context, dir string) ([]dto.GitWarning, error) {
		status, err := s.git().Status(ctx, dir)
		if err != nil {
			return nil, err
		}
		out := []dto.GitWarning{}
		for _, e := range status.Entries {
			if !e.Staged() || e.Index == 'D' || len(out) >= maxWarnings {
				continue
			}
			if likelySecret(e.Path) {
				out = append(out, dto.GitWarning{Path: e.Path, Reason: "secret"})
				continue
			}
			full, err := git.RepoFile(dir, e.Path)
			if err != nil {
				continue
			}
			if fi, err := os.Stat(full); err == nil && !fi.IsDir() && fi.Size() >= largeStagedFile {
				out = append(out, dto.GitWarning{Path: e.Path, Reason: "large", Size: fi.Size()})
			}
		}
		return out, nil
	})
}

// SetIdentity writes user.name and user.email for the repository, or for
// every repository of the user (global).
func (s *GitService) SetIdentity(ctx context.Context, projectID, name, email string, global bool) error {
	return s.change(ctx, "GitService.SetIdentity", projectID, "identity", func(ctx context.Context, dir string) error {
		return s.git().SetIdentity(ctx, dir, git.Identity{Name: name, Email: email}, global)
	})
}

// Fetch downloads the commits of a remote ("" for every remote).
func (s *GitService) Fetch(ctx context.Context, projectID, remote string) error {
	return s.network(ctx, "GitService.Fetch", projectID, "fetch", func(ctx context.Context, dir string, progress func(string)) error {
		if err := s.git().Fetch(ctx, dir, remote, progress); err != nil {
			return err
		}
		s.syncRemotes(ctx, projectID, dir)
		return nil
	})
}

func (s *GitService) syncRemotes(ctx context.Context, projectID, dir string) {
	if s.deps == nil {
		return
	}
	if remotes, err := s.git().Remotes(ctx, dir); err == nil {
		if _, err := s.deps.discovery.SyncRemotes(ctx, projectID, remotes); err != nil {
			s.logger.Debug("remotes not saved", "error", err)
		}
	}
}

// FetchMany fetches several repositories in a background job, a few at a
// time, and returns the ID of the job. Failures do not stop the others.
func (s *GitService) FetchMany(ctx context.Context, projectIDs []string) (string, error) {
	return invoke(ctx, s.logger, "GitService.FetchMany", func(context.Context) (string, error) {
		if len(projectIDs) == 0 || len(projectIDs) > maxVisibleRequests {
			return "", core.E(core.CodeInvalidArgument, nil, "field", "projectIds")
		}
		for _, id := range projectIDs {
			if _, err := core.ParseID(id); err != nil {
				return "", err
			}
		}
		ids := append([]string{}, projectIDs...)
		id, err := s.jobs.Submit(jobs.Spec{ //nolint:contextcheck // background job
			Kind: "git.fetchMany", Target: "selection", Priority: jobs.PriorityNormal,
			Run: func(ctx context.Context, j *jobs.Job) error {
				return s.fetchAll(ctx, ids, func(done int) { j.Progress(int64(done), int64(len(ids)), "", "") })
			},
		})
		if err != nil {
			return "", err
		}
		return id.String(), nil
	})
}

// fetchAll fetches every remote of the repositories, DefaultRefreshConcurrency
// at a time.
func (s *GitService) fetchAll(ctx context.Context, projectIDs []string, progress func(done int)) error {
	var (
		mu   sync.Mutex
		done int
		wg   sync.WaitGroup
	)
	sem := make(chan struct{}, git.DefaultRefreshConcurrency)
	for _, id := range projectIDs {
		if ctx.Err() != nil {
			break
		}
		sem <- struct{}{}
		wg.Go(func() {
			defer func() { <-sem }()
			dir, err := s.statuses.Dir(ctx, id)
			if err == nil {
				err = s.git().Fetch(ctx, dir, "", nil)
				s.completed(ctx, id, "fetch", err)
			}
			mu.Lock()
			done++
			if progress != nil {
				progress(done)
			}
			mu.Unlock()
		})
	}
	wg.Wait()
	return ctx.Err()
}

// Pull joins the commits of the upstream branch, with the strategy of the
// settings. With autostash, local changes are put aside and restored.
func (s *GitService) Pull(ctx context.Context, projectID string, autostash bool) error {
	strategy := git.PullFastForward
	if s.deps != nil {
		strategy = git.PullStrategy(settings.Get[string](s.deps.settings, settings.KeyGitPullStrategy))
	}
	return s.network(ctx, "GitService.Pull", projectID, "pull", func(ctx context.Context, dir string, progress func(string)) error {
		return s.git().Pull(ctx, dir, strategy, autostash, progress)
	})
}

// Push sends the current branch.
func (s *GitService) Push(ctx context.Context, projectID string, req dto.GitPushRequest) error {
	return s.network(ctx, "GitService.Push", projectID, "push", func(ctx context.Context, dir string, progress func(string)) error {
		return s.git().Push(ctx, dir, git.PushOptions{
			SetUpstream: req.SetUpstream, Remote: req.Remote, ForceWithLease: req.ForceWithLease, Tags: req.Tags,
		}, progress)
	})
}

// Branches lists the local and remote branches.
func (s *GitService) Branches(ctx context.Context, projectID string) ([]dto.GitBranch, error) {
	return gitRead(ctx, s, "GitService.Branches", projectID, func(ctx context.Context, dir string) ([]dto.GitBranch, error) {
		list, err := s.git().Branches(ctx, dir)
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitBranch, 0, len(list))
		for _, b := range list {
			out = append(out, dto.GitBranch{
				Name: b.Name, Remote: b.Remote, Current: b.Current, Commit: b.Commit, Upstream: b.Upstream,
				UpstreamGone: b.UpstreamGone, HasAheadBehind: b.HasAheadBehind, Ahead: b.Ahead, Behind: b.Behind,
				Date: core.UnixMilli(b.Date), Author: b.Author, Subject: b.Subject,
			})
		}
		return out, nil
	})
}

// Switch checks a branch out. A remote branch ("origin/x") gets a local
// tracking branch. With stash, local changes are stashed first.
func (s *GitService) Switch(ctx context.Context, projectID, branch string, remote, stash bool) error {
	return s.change(ctx, "GitService.Switch", projectID, "switch", func(ctx context.Context, dir string) error {
		g := s.git()
		if stash {
			// "Leave my changes": the stash belongs to the branch left and is
			// offered back when the user returns to it.
			current := ""
			if st, err := g.Status(ctx, dir); err == nil {
				current = st.Head.Branch
			}
			err := g.StashPush(ctx, dir, git.StashOptions{Message: git.LeftChangesPrefix + current, Untracked: true})
			if err != nil && core.CodeOf(err) != core.CodeGitNothingToCommit {
				return err
			}
		}
		if remote {
			_, err := g.SwitchRemote(ctx, dir, branch)
			return err
		}
		return g.Switch(ctx, dir, branch)
	})
}

// CreateBranch creates a branch at start (empty: HEAD) and checks it out
// when checkout is true.
func (s *GitService) CreateBranch(ctx context.Context, projectID, name, start string, checkout bool) error {
	return s.change(ctx, "GitService.CreateBranch", projectID, "branch", func(ctx context.Context, dir string) error {
		return s.git().CreateBranch(ctx, dir, name, start, checkout)
	})
}

// DeleteBranch deletes a local branch. Without force, a branch with
// commits found nowhere else is kept (GIT_BRANCH_NOT_MERGED).
func (s *GitService) DeleteBranch(ctx context.Context, projectID, name string, force bool) error {
	return s.change(ctx, "GitService.DeleteBranch", projectID, "branch", func(ctx context.Context, dir string) error {
		return s.git().DeleteBranch(ctx, dir, name, force)
	})
}

// DeleteRemoteBranch deletes a branch on its remote ("origin/x").
func (s *GitService) DeleteRemoteBranch(ctx context.Context, projectID, remoteBranch string) error {
	return s.network(ctx, "GitService.DeleteRemoteBranch", projectID, "branch", func(ctx context.Context, dir string, _ func(string)) error {
		return s.git().DeleteRemoteBranch(ctx, dir, remoteBranch)
	})
}

// RenameBranch renames a local branch.
func (s *GitService) RenameBranch(ctx context.Context, projectID, from, to string) error {
	return s.change(ctx, "GitService.RenameBranch", projectID, "branch", func(ctx context.Context, dir string) error {
		return s.git().RenameBranch(ctx, dir, from, to)
	})
}

// Log reads a page of history.
func (s *GitService) Log(ctx context.Context, projectID string, req dto.GitLogRequest) ([]dto.GitCommit, error) {
	return gitRead(ctx, s, "GitService.Log", projectID, func(ctx context.Context, dir string) ([]dto.GitCommit, error) {
		list, err := s.git().Log(ctx, dir, git.LogOptions{
			Ref: req.Ref, All: req.All, Path: req.Path, Search: req.Search, Skip: req.Skip, Max: req.Max,
		})
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitCommit, 0, len(list))
		for _, c := range list {
			out = append(out, toGitCommit(c))
		}
		return out, nil
	})
}

// CommitDetail reads a commit and the files it changed.
func (s *GitService) CommitDetail(ctx context.Context, projectID, hash string) (dto.GitCommitDetail, error) {
	return gitRead(ctx, s, "GitService.CommitDetail", projectID, func(ctx context.Context, dir string) (dto.GitCommitDetail, error) {
		c, err := s.git().Show(ctx, dir, hash)
		if err != nil {
			return dto.GitCommitDetail{}, err
		}
		files, truncated, err := s.git().CommitDiff(ctx, dir, c.Hash)
		if err != nil {
			return dto.GitCommitDetail{}, err
		}
		return dto.GitCommitDetail{Commit: toGitCommit(c), Files: toFileDiffs(files), Truncated: truncated}, nil
	})
}

// Stashes lists the stash entries.
func (s *GitService) Stashes(ctx context.Context, projectID string) ([]dto.GitStash, error) {
	return gitRead(ctx, s, "GitService.Stashes", projectID, func(ctx context.Context, dir string) ([]dto.GitStash, error) {
		list, err := s.git().Stashes(ctx, dir)
		if err != nil {
			return nil, err
		}
		out := make([]dto.GitStash, 0, len(list))
		for _, st := range list {
			out = append(out, dto.GitStash{Index: st.Index, Commit: st.Commit, Date: core.UnixMilli(st.Date), Message: st.Message})
		}
		return out, nil
	})
}

// StashPush puts the local changes aside.
func (s *GitService) StashPush(ctx context.Context, projectID string, req dto.GitStashRequest) error {
	return s.change(ctx, "GitService.StashPush", projectID, "stash", func(ctx context.Context, dir string) error {
		return s.git().StashPush(ctx, dir, git.StashOptions{Message: req.Message, Untracked: req.Untracked, StagedOnly: req.StagedOnly})
	})
}

// StashDiff reads the changes kept in a stash entry.
func (s *GitService) StashDiff(ctx context.Context, projectID string, index int) ([]dto.GitFileDiff, error) {
	return gitRead(ctx, s, "GitService.StashDiff", projectID, func(ctx context.Context, dir string) ([]dto.GitFileDiff, error) {
		files, err := s.git().StashDiff(ctx, dir, index)
		if err != nil {
			return nil, err
		}
		return toFileDiffs(files), nil
	})
}

// StashApply restores a stash entry; pop also removes it.
func (s *GitService) StashApply(ctx context.Context, projectID string, index int, pop bool) error {
	return s.change(ctx, "GitService.StashApply", projectID, "stash", func(ctx context.Context, dir string) error {
		return s.git().StashApply(ctx, dir, index, pop)
	})
}

// StashDrop deletes a stash entry. The interface asks for a confirmation.
func (s *GitService) StashDrop(ctx context.Context, projectID string, index int) error {
	return s.change(ctx, "GitService.StashDrop", projectID, "stash", func(ctx context.Context, dir string) error {
		return s.git().StashDrop(ctx, dir, index)
	})
}

func toGitCommit(c git.Commit) dto.GitCommit {
	out := dto.GitCommit{
		Hash: c.Hash, Parents: c.Parents, AuthorName: c.AuthorName, AuthorEmail: c.AuthorEmail,
		AuthorTime: core.UnixMilli(c.AuthorTime), Subject: c.Subject, Refs: c.Refs,
	}
	if out.Parents == nil {
		out.Parents = []string{}
	}
	if out.Refs == nil {
		out.Refs = []string{}
	}
	return out
}

func toFileDiffs(files []git.FileDiff) []dto.GitFileDiff {
	out := make([]dto.GitFileDiff, 0, len(files))
	for _, f := range files {
		out = append(out, toFileDiff(f))
	}
	return out
}

func toFileDiff(f git.FileDiff) dto.GitFileDiff {
	out := dto.GitFileDiff{
		Path: f.Path, OldPath: f.OldPath, Status: string(f.Status), OldMode: f.OldMode, NewMode: f.NewMode,
		Binary: f.Binary, Similarity: f.Similarity, Additions: f.Additions, Deletions: f.Deletions,
		Hunks: make([]dto.GitHunk, 0, len(f.Hunks)),
	}
	for _, h := range f.Hunks {
		dh := dto.GitHunk{Header: h.Header, OldStart: h.OldStart, NewStart: h.NewStart, Lines: make([]dto.GitDiffLine, 0, len(h.Lines))}
		for _, l := range h.Lines {
			dh.Lines = append(dh.Lines, dto.GitDiffLine{Kind: string(l.Kind), Text: l.Text, Old: l.Old, New: l.New, NoNewline: l.NoNewline})
		}
		out.Hunks = append(out.Hunks, dh)
	}
	return out
}

// maxBackup bounds the copies made before a discard.
const maxBackup = 64 << 20

// backup copies the tracked files about to be discarded to the backup
// folder (<data>/discarded/<time>/<path>), 64 MB at most.
func (s *GitService) backup(dir string, paths []string) error {
	if s.deps == nil || s.deps.backupDir == "" || len(paths) == 0 {
		return nil
	}
	target := filepath.Join(s.deps.backupDir, time.Now().UTC().Format("20060102-150405.000"))
	var total int64
	for _, rel := range paths {
		src, err := git.RepoFile(dir, rel)
		if err != nil {
			continue // deleted from the working tree: nothing to keep
		}
		fi, err := os.Stat(src)
		if err != nil || fi.IsDir() || total+fi.Size() > maxBackup {
			continue
		}
		data, err := os.ReadFile(src) //nolint:gosec // resolved inside the repository
		if err != nil {
			continue
		}
		dst := filepath.Join(target, filepath.FromSlash(rel))
		if !strings.HasPrefix(dst, target+string(filepath.Separator)) {
			continue
		}
		if err := os.MkdirAll(filepath.Dir(dst), 0o750); err != nil {
			return core.E(core.CodePathAccessDenied, err, "path", target)
		}
		if err := os.WriteFile(dst, data, 0o600); err != nil { //nolint:gosec // dst is checked to stay in the backup folder above
			return core.E(core.CodePathAccessDenied, err, "path", target)
		}
		total += fi.Size()
	}
	return nil
}

// UndoCommit removes the last commit, its changes staged again. A commit
// already pushed is kept (GIT_COMMIT_PUSHED).
func (s *GitService) UndoCommit(ctx context.Context, projectID string) error {
	return s.change(ctx, "GitService.UndoCommit", projectID, "undo", func(ctx context.Context, dir string) error {
		return s.git().UndoLastCommit(ctx, dir)
	})
}

// CherryPick applies a commit on the current branch.
func (s *GitService) CherryPick(ctx context.Context, projectID, hash string) error {
	return s.change(ctx, "GitService.CherryPick", projectID, "cherry-pick", func(ctx context.Context, dir string) error {
		return s.git().CherryPick(ctx, dir, hash)
	})
}

// Revert creates a commit that undoes another.
func (s *GitService) Revert(ctx context.Context, projectID, hash string) error {
	return s.change(ctx, "GitService.Revert", projectID, "revert", func(ctx context.Context, dir string) error {
		return s.git().Revert(ctx, dir, hash)
	})
}

// CreateTag tags a commit (annotated when message is not empty).
func (s *GitService) CreateTag(ctx context.Context, projectID, name, hash, message string) error {
	return s.change(ctx, "GitService.CreateTag", projectID, "tag", func(ctx context.Context, dir string) error {
		return s.git().CreateTag(ctx, dir, name, hash, message)
	})
}

// Merge merges a branch into the current one (squash: changes staged,
// commit left to the user).
func (s *GitService) Merge(ctx context.Context, projectID, branch string, squash bool) error {
	return s.change(ctx, "GitService.Merge", projectID, "merge", func(ctx context.Context, dir string) error {
		return s.git().Merge(ctx, dir, branch, squash)
	})
}

// Rebase replays the current branch on another one.
func (s *GitService) Rebase(ctx context.Context, projectID, onto string) error {
	return s.change(ctx, "GitService.Rebase", projectID, "rebase", func(ctx context.Context, dir string) error {
		return s.git().Rebase(ctx, dir, onto)
	})
}

// ContinueOperation continues (or, with abort, abandons) the merge,
// rebase, cherry-pick or revert in progress.
func (s *GitService) ContinueOperation(ctx context.Context, projectID string, abort bool) error {
	return s.change(ctx, "GitService.ContinueOperation", projectID, "continue", func(ctx context.Context, dir string) error {
		return s.git().Continue(ctx, dir, abort)
	})
}

// ResolveConflict keeps "ours" or "theirs" for a file in conflict.
func (s *GitService) ResolveConflict(ctx context.Context, projectID, path, side string) error {
	return s.change(ctx, "GitService.ResolveConflict", projectID, "resolve", func(ctx context.Context, dir string) error {
		return s.git().ResolveConflict(ctx, dir, path, side)
	})
}

// Ignore adds a pattern to the .gitignore of the repository.
func (s *GitService) Ignore(ctx context.Context, projectID, pattern string) error {
	return s.change(ctx, "GitService.Ignore", projectID, "ignore", func(ctx context.Context, dir string) error {
		return s.git().Ignore(ctx, dir, pattern)
	})
}

// CompareBranches compares head with base.
func (s *GitService) CompareBranches(ctx context.Context, projectID, base, head string) (dto.GitBranchComparison, error) {
	return gitRead(ctx, s, "GitService.CompareBranches", projectID, func(ctx context.Context, dir string) (dto.GitBranchComparison, error) {
		c, err := s.git().CompareBranches(ctx, dir, base, head)
		if err != nil {
			return dto.GitBranchComparison{}, err
		}
		out := dto.GitBranchComparison{Ahead: c.Ahead, Behind: c.Behind, Commits: make([]dto.GitCommit, 0, len(c.Commits)), Files: toFileDiffs(c.Files)}
		for _, cm := range c.Commits {
			out.Commits = append(out.Commits, toGitCommit(cm))
		}
		return out, nil
	})
}

// LeftChanges returns the index of the stash left on the current branch
// ("Leave my changes"), or -1.
func (s *GitService) LeftChanges(ctx context.Context, projectID string) (int, error) {
	return gitRead(ctx, s, "GitService.LeftChanges", projectID, func(ctx context.Context, dir string) (int, error) {
		st, err := s.git().Status(ctx, dir)
		if err != nil || st.Head.Branch == "" {
			return -1, err
		}
		return s.git().LeftChanges(ctx, dir, st.Head.Branch)
	})
}
