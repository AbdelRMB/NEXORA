package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
)

// JobsService lists and controls the background jobs.
type JobsService struct {
	manager *jobs.Manager
	logger  *slog.Logger
}

// NewJobsService returns a ready-to-bind JobsService.
func NewJobsService(manager *jobs.Manager, logger *slog.Logger) *JobsService {
	return &JobsService{manager: manager, logger: core.ModuleLogger(logger, "jobs")}
}

// List returns the queued, running and paused jobs, oldest first.
func (s *JobsService) List() []dto.Job {
	infos := s.manager.List()
	out := make([]dto.Job, len(infos))
	for i, j := range infos {
		out[i] = dto.Job{
			ID: j.ID.String(), Kind: j.Kind, State: string(j.State),
			Done: j.Done, Total: j.Total, Phase: j.Phase, Message: j.Message,
			CreatedAt: core.UnixMilli(j.CreatedAt),
		}
	}
	return out
}

func (s *JobsService) control(ctx context.Context, name, id string, fn func(core.ID) error) error {
	return invokeErr(ctx, s.logger, name, func(context.Context) error {
		parsed, err := core.ParseID(id)
		if err != nil {
			return err
		}
		return fn(parsed)
	})
}

// Cancel stops a job.
func (s *JobsService) Cancel(ctx context.Context, id string) error {
	return s.control(ctx, "JobsService.Cancel", id, s.manager.Cancel)
}

// Pause suspends a running job.
func (s *JobsService) Pause(ctx context.Context, id string) error {
	return s.control(ctx, "JobsService.Pause", id, s.manager.Pause)
}

// Resume restarts a paused job.
func (s *JobsService) Resume(ctx context.Context, id string) error {
	return s.control(ctx, "JobsService.Resume", id, s.manager.Resume)
}
