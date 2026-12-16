package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
)

// JobKindGitStatus is the kind of the background job that reads the status
// of every repository.
const JobKindGitStatus = "git.status"

// maxStatusEntries bounds the paths returned by GitService.Status.
const maxStatusEntries = 5000

// GitService reads the state of the Git repositories.
type GitService struct {
	statuses *git.Statuses
	jobs     *jobs.Manager
	logger   *slog.Logger
	// deps is nil in tests that only read statuses.
	deps  *gitDeps
	sizes sizeCache
}

// NewGitService returns a ready-to-bind GitService.
func NewGitService(statuses *git.Statuses, manager *jobs.Manager, logger *slog.Logger) *GitService {
	return &GitService{statuses: statuses, jobs: manager, logger: core.ModuleLogger(logger, "git")}
}

// Info tells whether git is installed and recent enough. It never fails:
// an unusable git is described by ErrorCode.
func (s *GitService) Info(ctx context.Context) dto.GitInfo {
	info := dto.GitInfo{Minimum: git.MinVersion.String()}
	detected, err := s.statuses.Git().Detect(ctx)
	if err != nil {
		appErr := core.AsAppError(err)
		info.ErrorCode, info.Version = string(appErr.Code), appErr.Params["version"]
		return info
	}
	info.Available, info.Version = true, detected.Version.String()
	return info
}

// Status reads the status of a project's repository now, saves its summary
// and returns it.
func (s *GitService) Status(ctx context.Context, projectID string) (dto.GitStatus, error) {
	return invoke(ctx, s.logger, "GitService.Status", func(ctx context.Context) (dto.GitStatus, error) {
		if _, err := core.ParseID(projectID); err != nil {
			return dto.GitStatus{}, err
		}
		status, err := s.statuses.Read(ctx, projectID)
		if err != nil {
			return dto.GitStatus{}, err
		}
		return toGitStatus(status), nil
	})
}

// Refresh reads the status of every repository in the background and
// returns the ID of the job. A refresh already running is reused.
func (s *GitService) Refresh(ctx context.Context) (string, error) {
	return invoke(ctx, s.logger, "GitService.Refresh", func(context.Context) (string, error) {
		// The refresh outlives this call: the job manager gives it its own context.
		return s.startRefresh() //nolint:contextcheck // background job
	})
}

// startRefresh submits the refresh job, or returns the running one.
func (s *GitService) startRefresh() (string, error) {
	id, err := s.jobs.Submit(jobs.Spec{
		Kind: JobKindGitStatus, Target: "all", Priority: jobs.PriorityLow,
		Run: func(ctx context.Context, j *jobs.Job) error {
			return s.statuses.RefreshAll(ctx, git.DefaultRefreshConcurrency, func(done, total int64) {
				j.Progress(done, total, "", "")
			})
		},
	})
	if core.CodeOf(err) == core.CodeJobAlreadyRunning {
		for _, job := range s.jobs.List() {
			if job.Kind == JobKindGitStatus && job.Target == "all" {
				return job.ID.String(), nil
			}
		}
	}
	if err != nil {
		return "", err
	}
	return id.String(), nil
}

func toGitStatus(s git.Status) dto.GitStatus {
	c := s.Counts()
	out := dto.GitStatus{
		Head:     dto.GitHead{Branch: s.Head.Branch, Commit: s.Head.Commit, Detached: s.Head.Detached, Unborn: s.Head.Unborn},
		Upstream: s.Upstream, HasAheadBehind: s.HasAheadBehind, Ahead: s.Ahead, Behind: s.Behind,
		Staged: c.Staged, Unstaged: c.Unstaged, Untracked: c.Untracked, Conflicts: c.Conflicts,
		Entries: make([]dto.GitEntry, 0, min(len(s.Entries), maxStatusEntries)),
	}
	for i, e := range s.Entries {
		if i == maxStatusEntries {
			out.Truncated = true
			break
		}
		out.Entries = append(out.Entries, dto.GitEntry{
			Kind: string(e.Kind), Path: e.Path, OrigPath: e.OrigPath,
			Index: string(e.Index), Worktree: string(e.Worktree),
			Staged: e.Staged(), Unstaged: e.Unstaged(), Submodule: e.Submodule.IsSubmodule,
		})
	}
	return out
}
