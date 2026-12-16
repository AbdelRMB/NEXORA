package app

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
)

// gitJob runs a long git operation in a job (visible, cancellable) and
// waits for it.
func (s *GitHubService) gitJob(ctx context.Context, kind, target string, fn func(ctx context.Context, progress func(string)) error) error {
	done := make(chan error, 1)
	_, err := s.jobs.Submit(jobs.Spec{ //nolint:contextcheck // background job
		Kind: kind, Target: target, Priority: jobs.PriorityHigh,
		Run: func(jctx context.Context, j *jobs.Job) error {
			err := fn(jctx, func(line string) { j.Progress(0, 0, kind, line) })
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
}

// Clone clones a repository into parent/name and adds it to the projects.
// It returns the ID of the new project.
func (s *GitHubService) Clone(ctx context.Context, url, parent, name string) (string, error) {
	return invoke(ctx, s.logger, "GitHubService.Clone", func(ctx context.Context) (string, error) {
		if err := git.ValidateCloneURL(url); err != nil {
			return "", err
		}
		var dir string
		err := s.gitJob(ctx, "git.clone", name, func(ctx context.Context, progress func(string)) error {
			var err error
			dir, err = s.statuses.Git().Clone(ctx, url, parent, name, progress)
			return err
		})
		if err != nil {
			return "", err
		}
		return s.discovery.AddProject(ctx, dir)
	})
}

// CreateRepository creates a local repository (README, .gitignore and
// licence from GitHub's templates), commits them, adds it to the projects
// and publishes it on GitHub when asked. It returns the project ID.
func (s *GitHubService) CreateRepository(ctx context.Context, req dto.GitHubCreateRequest) (string, error) {
	return invoke(ctx, s.logger, "GitHubService.CreateRepository", func(ctx context.Context) (string, error) {
		if err := github.ValidName(req.Name); err != nil {
			return "", err
		}
		if len(req.Description) > 350 || strings.ContainsAny(req.Description, "\r\n") {
			return "", core.E(core.CodeInvalidArgument, nil, "field", "description")
		}
		files, err := s.templates(ctx, req)
		if err != nil {
			return "", err
		}
		g := s.statuses.Git()
		dir, err := g.Init(ctx, req.Parent, req.Name, "main")
		if err != nil {
			return "", err
		}
		for name, content := range files {
			if err := os.WriteFile(filepath.Join(dir, name), []byte(content), 0o644); err != nil { //nolint:gosec // new project files
				return "", core.E(core.CodePathAccessDenied, err, "path", dir)
			}
		}
		if len(files) > 0 {
			if err := g.StageAll(ctx, dir); err != nil {
				return "", err
			}
			if _, err := g.Commit(ctx, dir, "Initial commit", false); err != nil {
				return "", err
			}
		}
		id, err := s.discovery.AddProject(ctx, dir)
		if err != nil {
			return "", err
		}
		if req.Publish {
			if err := s.publish(ctx, id, dir, dto.GitHubPublishRequest{Name: req.Name, Description: req.Description, Org: req.Org, Private: req.Private}); err != nil {
				return id, err
			}
		}
		return id, nil
	})
}

// templates builds the first files of a new repository.
func (s *GitHubService) templates(ctx context.Context, req dto.GitHubCreateRequest) (map[string]string, error) {
	files := map[string]string{}
	if req.Readme {
		readme := "# " + req.Name + "\n"
		if req.Description != "" {
			readme += "\n" + req.Description + "\n"
		}
		files["README.md"] = readme
	}
	if req.Gitignore == "" && req.License == "" {
		return files, nil
	}
	if err := s.ready(); err != nil {
		return nil, err
	}
	if req.Gitignore != "" {
		body, err := s.client.GitignoreTemplate(ctx, req.Gitignore)
		if err != nil {
			return nil, err
		}
		files[".gitignore"] = body
	}
	if req.License != "" {
		body, err := s.client.LicenseTemplate(ctx, req.License)
		if err != nil {
			return nil, err
		}
		holder := ""
		if acc, err := s.auth.Account(ctx); err == nil && acc != nil {
			holder = acc.Name
			if holder == "" {
				holder = acc.Login
			}
		}
		year := strconv.Itoa(s.clock.Now().Year())
		body = strings.NewReplacer("[year]", year, "[yyyy]", year, "[fullname]", holder, "[name of copyright owner]", holder).Replace(body)
		files["LICENSE"] = body
	}
	return files, nil
}

// Publish creates the repository on GitHub, adds it as "origin" and pushes
// the current branch to it.
func (s *GitHubService) Publish(ctx context.Context, projectID string, req dto.GitHubPublishRequest) error {
	return invokeErr(ctx, s.logger, "GitHubService.Publish", func(ctx context.Context) error {
		if _, err := core.ParseID(projectID); err != nil {
			return err
		}
		dir, err := s.statuses.Dir(ctx, projectID)
		if err != nil {
			return err
		}
		return s.publish(ctx, projectID, dir, req)
	})
}

func (s *GitHubService) publish(ctx context.Context, projectID, dir string, req dto.GitHubPublishRequest) error {
	if err := s.ready(); err != nil {
		return err
	}
	g := s.statuses.Git()
	remotes, err := g.Remotes(ctx, dir)
	if err != nil {
		return err
	}
	for _, r := range remotes {
		if r.Name == "origin" {
			return core.E(core.CodeConflict, nil, "remote", "origin")
		}
	}
	repo, err := s.client.CreateRepository(ctx, github.NewRepository{Org: req.Org, Name: req.Name, Description: req.Description, Private: req.Private})
	if err != nil {
		return err
	}
	if err := g.AddRemote(ctx, dir, "origin", repo.CloneURL); err != nil {
		return err
	}
	if st, err := g.Status(ctx, dir); err == nil && !st.Head.Unborn {
		if err := s.gitJob(ctx, "git.push", projectID, func(ctx context.Context, progress func(string)) error {
			return g.Push(ctx, dir, git.PushOptions{SetUpstream: true, Remote: "origin"}, progress)
		}); err != nil {
			return err
		}
	}
	s.syncProject(ctx, projectID, dir)
	return nil
}

// syncProject saves the remotes and reads the status again.
func (s *GitHubService) syncProject(ctx context.Context, projectID, dir string) {
	if remotes, err := s.statuses.Git().Remotes(ctx, dir); err == nil {
		if _, err := s.discovery.SyncRemotes(ctx, projectID, remotes); err != nil {
			s.logger.Debug("remotes not saved", "error", err)
		}
	}
	if _, err := s.statuses.Read(ctx, projectID); err != nil {
		s.logger.Debug("status not read", "error", err)
	}
	s.bus.Publish(context.WithoutCancel(ctx), EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: []string{projectID}})
}

// sameForm builds the URL of fullName in the form of an existing URL (SSH
// or HTTPS).
func sameForm(existing, fullName string) string {
	if strings.HasPrefix(existing, "git@") || strings.HasPrefix(strings.ToLower(existing), "ssh://") {
		return "git@github.com:" + fullName + ".git"
	}
	return "https://github.com/" + fullName + ".git"
}

// Fork forks the repository of a project on GitHub, then makes the fork
// "origin" and the original "upstream", as GitHub Desktop does.
func (s *GitHubService) Fork(ctx context.Context, projectID, org string) error {
	return invokeErr(ctx, s.logger, "GitHubService.Fork", func(ctx context.Context) error {
		if err := s.ready(); err != nil {
			return err
		}
		item, err := s.project(ctx, projectID)
		if err != nil {
			return err
		}
		dir, err := s.statuses.Dir(ctx, projectID)
		if err != nil {
			return err
		}
		fork, err := s.client.Fork(ctx, item.Owner, item.Name, org)
		if err != nil {
			return err
		}
		g := s.statuses.Git()
		if item.Remote == "origin" {
			if err := g.RenameRemote(ctx, dir, "origin", "upstream"); err != nil {
				return err
			}
		}
		if err := g.AddRemote(ctx, dir, "origin", sameForm(item.RemoteURL, fork.FullName)); err != nil {
			return err
		}
		s.syncProject(ctx, projectID, dir)
		return nil
	})
}

// SyncFork brings the commits of the parent repository into the default
// branch of the fork, on GitHub (merge-upstream).
func (s *GitHubService) SyncFork(ctx context.Context, projectID string) error {
	return invokeErr(ctx, s.logger, "GitHubService.SyncFork", func(ctx context.Context) error {
		if err := s.ready(); err != nil {
			return err
		}
		item, err := s.project(ctx, projectID)
		if err != nil {
			return err
		}
		if !item.Fork || item.DefaultBranch == "" {
			return core.E(core.CodeConflict, nil)
		}
		if err := s.client.MergeUpstream(ctx, item.Owner, item.Name, item.DefaultBranch); err != nil {
			return err
		}
		_, err = s.refreshAfter(ctx, item)
		return err
	})
}

func (s *GitHubService) refreshAfter(ctx context.Context, item dto.GitHubRepo) (dto.GitHubRepo, error) {
	if err := s.refreshOne(ctx, github.PriorityUser, item, true); err != nil {
		return item, err
	}
	s.bus.Publish(ctx, EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: []string{item.ProjectID}})
	return item, nil
}

// UpdateRemoteURL points the remote of a renamed or transferred repository
// to its new name (git remote set-url), after the user confirmed it.
func (s *GitHubService) UpdateRemoteURL(ctx context.Context, projectID string) error {
	return invokeErr(ctx, s.logger, "GitHubService.UpdateRemoteURL", func(ctx context.Context) error {
		item, err := s.project(ctx, projectID)
		if err != nil {
			return err
		}
		if item.RenamedTo == "" {
			return core.E(core.CodeConflict, nil)
		}
		dir, err := s.statuses.Dir(ctx, projectID)
		if err != nil {
			return err
		}
		if err := s.statuses.Git().SetRemoteURL(ctx, dir, item.Remote, sameForm(item.RemoteURL, item.RenamedTo)); err != nil {
			return err
		}
		s.syncProject(ctx, projectID, dir)
		return nil
	})
}
