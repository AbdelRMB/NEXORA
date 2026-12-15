package app

import (
	"context"
	"log/slog"
	"strings"
	"sync"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/settings"
)

// JobKindDiscovery is the kind of the background job of a scan.
const JobKindDiscovery = "discovery.scan"

// Limits of the lists returned to the interface.
const (
	maxRuns     = 20
	maxProjects = 2000
)

// DiscoveryService finds the projects of the computer.
type DiscoveryService struct {
	svc      *discovery.Service
	jobs     *jobs.Manager
	settings *settings.Registry
	logger   *slog.Logger

	mu    sync.Mutex
	jobID core.ID
}

// NewDiscoveryService returns a ready-to-bind DiscoveryService.
func NewDiscoveryService(svc *discovery.Service, manager *jobs.Manager, registry *settings.Registry, logger *slog.Logger) *DiscoveryService {
	return &DiscoveryService{svc: svc, jobs: manager, settings: registry, logger: core.ModuleLogger(logger, "discovery")}
}

// Volumes lists the drives of the computer, including known drives that
// are unplugged.
func (s *DiscoveryService) Volumes(ctx context.Context) ([]dto.DiscoveryVolume, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Volumes", func(ctx context.Context) ([]dto.DiscoveryVolume, error) {
		volumes, err := s.svc.Volumes(ctx)
		if err != nil {
			return nil, err
		}
		out := make([]dto.DiscoveryVolume, 0, len(volumes))
		for _, v := range volumes {
			out = append(out, dto.DiscoveryVolume{
				ID: v.ID, Root: v.Volume.Root, Label: v.Volume.Label, Kind: string(v.Volume.Kind),
				FileSystem: v.Volume.FileSystem, SSD: v.SSD, Total: v.Volume.Total, Free: v.Volume.Free,
				Included: v.Included, Present: v.Present, LastScannedAt: v.LastScannedAt,
			})
		}
		return out, nil
	})
}

// SetVolumeIncluded includes a drive in full scans, or excludes it.
func (s *DiscoveryService) SetVolumeIncluded(ctx context.Context, id string, included bool) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.SetVolumeIncluded", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.svc.SetVolumeIncluded(ctx, id, included)
	})
}

// Roots lists the folders scanned in "selected folders" mode.
func (s *DiscoveryService) Roots(ctx context.Context) ([]dto.DiscoveryRoot, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Roots", func(ctx context.Context) ([]dto.DiscoveryRoot, error) {
		roots, err := s.svc.Roots(ctx)
		if err != nil {
			return nil, err
		}
		out := make([]dto.DiscoveryRoot, 0, len(roots))
		for _, r := range roots {
			out = append(out, dto.DiscoveryRoot{ID: r.ID, Path: r.Path, CreatedAt: r.CreatedAt})
		}
		return out, nil
	})
}

// AddRoot adds an existing folder to the "selected folders" mode.
func (s *DiscoveryService) AddRoot(ctx context.Context, path string) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.AddRoot", func(ctx context.Context) error {
		return s.svc.AddRoot(ctx, path)
	})
}

// RemoveRoot removes a folder of the "selected folders" mode.
func (s *DiscoveryService) RemoveRoot(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.RemoveRoot", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.svc.RemoveRoot(ctx, id)
	})
}

// activeJob returns the job of the running scan, if any.
func (s *DiscoveryService) activeJob() (jobs.Info, bool) {
	s.mu.Lock()
	id := s.jobID
	s.mu.Unlock()
	if id == "" {
		return jobs.Info{}, false
	}
	for _, j := range s.jobs.List() {
		if j.ID == id {
			return j, true
		}
	}
	return jobs.Info{}, false
}

// Status returns whether a scan runs and its progress.
func (s *DiscoveryService) Status() dto.DiscoveryStatus {
	status := dto.DiscoveryStatus{}
	if job, ok := s.activeJob(); ok {
		status.Running, status.JobID, status.JobState = true, job.ID.String(), string(job.State)
	}
	if p, ok := s.svc.Status(); ok {
		status.Running = true
		status.Progress = &p
	}
	return status
}

// options reads the scan options from the settings.
func (s *DiscoveryService) options() discovery.Options {
	r := s.settings
	return discovery.Options{
		Mode: discovery.Mode(settings.Get[string](r, settings.KeyDiscoveryMode)),
		// NEXORA lists the GitHub repositories of the computer only.
		GitHubOnly:         true,
		NestedRepositories: settings.Get[bool](r, settings.KeyDiscoveryNested),
		FollowSymlinks:     settings.Get[bool](r, settings.KeyDiscoveryFollowLinks),
		IncludeBare:        settings.Get[bool](r, settings.KeyDiscoveryBare),
		Concurrency:        int(settings.Get[int64](r, settings.KeyDiscoveryConcurrency)),
		MaxDepth:           int(settings.Get[int64](r, settings.KeyDiscoveryMaxDepth)),
	}
}

// Start runs a scan in the background with the current settings and
// returns the ID of its job.
func (s *DiscoveryService) Start(ctx context.Context) (string, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Start", func(context.Context) (string, error) {
		opts := s.options()
		// The scan outlives this call: the job manager gives it its own context.
		id, err := s.jobs.Submit(jobs.Spec{ //nolint:contextcheck // background job
			Kind: JobKindDiscovery, Target: "computer", Priority: jobs.PriorityLow,
			Run: func(ctx context.Context, j *jobs.Job) error {
				return s.svc.Run(ctx, opts, j.Checkpoint, func(visited int64) { j.Progress(visited, 0, "", "") })
			},
		})
		if core.CodeOf(err) == core.CodeJobAlreadyRunning {
			return "", core.E(core.CodeDiscoveryAlreadyRunning, err)
		}
		if err != nil {
			return "", err
		}
		s.mu.Lock()
		s.jobID = id
		s.mu.Unlock()
		return id.String(), nil
	})
}

func (s *DiscoveryService) control(ctx context.Context, name string, fn func(core.ID) error) error {
	return invokeErr(ctx, s.logger, name, func(context.Context) error {
		job, ok := s.activeJob()
		if !ok {
			return core.E(core.CodeNotFound, nil)
		}
		return fn(job.ID)
	})
}

// Pause suspends the running scan.
func (s *DiscoveryService) Pause(ctx context.Context) error {
	return s.control(ctx, "DiscoveryService.Pause", s.jobs.Pause)
}

// Resume restarts a paused scan.
func (s *DiscoveryService) Resume(ctx context.Context) error {
	return s.control(ctx, "DiscoveryService.Resume", s.jobs.Resume)
}

// Cancel stops the running scan. What was found is kept.
func (s *DiscoveryService) Cancel(ctx context.Context) error {
	return s.control(ctx, "DiscoveryService.Cancel", s.jobs.Cancel)
}

// Runs lists the latest scans, newest first.
func (s *DiscoveryService) Runs(ctx context.Context) ([]dto.DiscoveryRun, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Runs", func(ctx context.Context) ([]dto.DiscoveryRun, error) {
		runs, err := s.svc.Runs(ctx, maxRuns)
		if err != nil {
			return nil, err
		}
		out := make([]dto.DiscoveryRun, 0, len(runs))
		for _, r := range runs {
			out = append(out, dto.DiscoveryRun{
				ID: r.ID, Mode: r.Mode, Status: r.Status, StartedAt: r.StartedAt, FinishedAt: r.FinishedAt.Int64,
				Visited: r.DirsVisited, Pruned: r.DirsPruned, Denied: r.AccessDenied, Repos: r.ReposFound,
				GitHub: r.GithubFound, Projects: r.ProjectsFound, ErrorCode: r.ErrorCode.String,
			})
		}
		return out, nil
	})
}

// Projects lists the discovered projects, newest first.
func (s *DiscoveryService) Projects(ctx context.Context) ([]dto.DiscoveredProject, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Projects", func(ctx context.Context) ([]dto.DiscoveredProject, error) {
		rows, err := s.svc.Projects(ctx, maxProjects)
		if err != nil {
			return nil, err
		}
		out := make([]dto.DiscoveredProject, 0, len(rows))
		for _, r := range rows {
			kind := r.RepoKind
			if kind == "" {
				kind = string(discovery.KindProject)
			}
			techs := []string{}
			if r.Technologies != "" {
				techs = strings.Split(r.Technologies, ",")
			}
			github := r.Provider == "github" && r.Host == "github.com" && r.Owner != "" && r.RepoName != ""
			// Scans keep GitHub repositories only; folders added by the user
			// are always listed.
			if !github && r.Source != discovery.SourceManual {
				continue
			}
			out = append(out, dto.DiscoveredProject{
				ID: r.ID, Name: r.Name, Path: r.Path, Status: r.Status, Source: r.Source, Kind: kind, Branch: r.HeadBranch,
				Provider: r.Provider, Owner: r.Owner, Repo: r.RepoName,
				GitHub: github,
				Clones: r.Clones, Technologies: techs, LastActivityAt: r.LastModifiedAt.Int64, FoundAt: r.CreatedAt,
			})
		}
		return out, nil
	})
}

// AddProject adds a folder chosen by the user (any folder, GitHub or not)
// and returns its project ID.
func (s *DiscoveryService) AddProject(ctx context.Context, path string) (string, error) {
	return invoke(ctx, s.logger, "DiscoveryService.AddProject", func(ctx context.Context) (string, error) {
		return s.svc.AddProject(ctx, path)
	})
}

// DeleteFromDisk moves the folder of a repository to the recycle bin and
// removes it from the catalogue. The frontend asks for confirmation first.
func (s *DiscoveryService) DeleteFromDisk(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.DeleteFromDisk", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.svc.DeleteFromDisk(ctx, id)
	})
}

// IgnoreProject removes a project from the catalogue; later scans do not
// import it again.
func (s *DiscoveryService) IgnoreProject(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.IgnoreProject", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.svc.IgnoreProject(ctx, id)
	})
}

// ExcludePath excludes a folder from the next scans.
func (s *DiscoveryService) ExcludePath(ctx context.Context, path string) error {
	return invokeErr(ctx, s.logger, "DiscoveryService.ExcludePath", func(ctx context.Context) error {
		return s.svc.ExcludePath(ctx, path)
	})
}

// TestExclusion tells whether a folder would be skipped, and why.
func (s *DiscoveryService) TestExclusion(ctx context.Context, path string) (dto.ExclusionTest, error) {
	return invoke(ctx, s.logger, "DiscoveryService.TestExclusion", func(ctx context.Context) (dto.ExclusionTest, error) {
		rule, excluded, err := s.svc.TestExclusion(ctx, path)
		if err != nil || !excluded {
			return dto.ExclusionTest{}, err
		}
		return dto.ExclusionTest{Excluded: true, Rule: &rule}, nil
	})
}

// Exclusions lists the exclusions applied to scans: built-in ones first,
// then the user's.
func (s *DiscoveryService) Exclusions(ctx context.Context) ([]discovery.Rule, error) {
	return invoke(ctx, s.logger, "DiscoveryService.Exclusions", func(ctx context.Context) ([]discovery.Rule, error) {
		volumes, err := s.svc.Volumes(ctx)
		if err != nil {
			return nil, err
		}
		return s.svc.Rules(ctx, volumes)
	})
}
