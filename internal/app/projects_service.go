package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// ProjectsService reads and changes the project catalogue, and opens
// projects in an editor or the file explorer.
type ProjectsService struct {
	repo   *projects.Repository
	logger *slog.Logger
	// onFavoriteChanged is called after a favourite was added or removed.
	onFavoriteChanged func()
	// actions are the dependencies of the changes (nil in read-only tests).
	actions *projectActions
}

// NewProjectsService returns a ready-to-bind ProjectsService.
func NewProjectsService(repo *projects.Repository, logger *slog.Logger) *ProjectsService {
	return &ProjectsService{repo: repo, logger: core.ModuleLogger(logger, "projects")}
}

func toStrings[T ~string](values []string) []T {
	out := make([]T, len(values))
	for i, v := range values {
		out[i] = T(v)
	}
	return out
}

// List returns one page of projects matching filter: favorites first,
// then by name. Lists hold the GitHub repositories and the folders added
// by the user.
func (s *ProjectsService) List(ctx context.Context, filter dto.ProjectFilter) (dto.ProjectPage, error) {
	return invoke(ctx, s.logger, "ProjectsService.List", func(ctx context.Context) (dto.ProjectPage, error) {
		page, err := s.repo.List(ctx, projects.Filter{
			Text: filter.Text, Statuses: toStrings[projects.Status](filter.Statuses), AllStatuses: filter.AllStatuses,
			Tags: filter.Tags, Languages: filter.Languages, Technologies: filter.Technologies,
			FavoritesOnly: filter.FavoritesOnly, VolumeID: filter.VolumeID, GitHub: filter.GitHub,
			GitStates: toStrings[projects.GitState](filter.GitStates), GitHubOrManual: true,
			Limit: filter.Limit, Offset: filter.Offset,
		})
		if err != nil {
			return dto.ProjectPage{}, err
		}
		out := dto.ProjectPage{
			Items: make([]dto.ProjectSummary, 0, len(page.Items)),
			Total: page.Total, Offset: page.Offset, Limit: page.Limit, HasMore: page.HasMore(),
		}
		for _, p := range page.Items {
			out.Items = append(out.Items, toSummary(p))
		}
		return out, nil
	})
}

// Get returns a project, whatever its status.
func (s *ProjectsService) Get(ctx context.Context, id string) (dto.Project, error) {
	return invoke(ctx, s.logger, "ProjectsService.Get", func(ctx context.Context) (dto.Project, error) {
		if _, err := core.ParseID(id); err != nil {
			return dto.Project{}, err
		}
		p, err := s.repo.Get(ctx, id)
		if err != nil {
			return dto.Project{}, err
		}
		return dto.Project{
			Summary: toSummary(p), DisplayName: p.DisplayName, Description: p.Description, Notes: p.Notes,
			Editor: p.Editor, Color: p.Color, Icon: p.Icon,
			PrimaryLanguage: p.PrimaryLanguage, VolumeID: p.VolumeID, ParentID: p.ParentID,
		}, nil
	})
}

// SetFavorite marks a project as favorite (pinned in the sidebar), or not.
func (s *ProjectsService) SetFavorite(ctx context.Context, id string, favorite bool) error {
	return invokeErr(ctx, s.logger, "ProjectsService.SetFavorite", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		if err := s.repo.SetFavorite(ctx, id, favorite); err != nil {
			return err
		}
		if s.onFavoriteChanged != nil {
			s.onFavoriteChanged() // favourite repositories are watched
		}
		return nil
	})
}

func toSummary(p projects.Project) dto.ProjectSummary {
	out := dto.ProjectSummary{
		ID: p.ID, Name: p.Name, Title: p.Title(), Path: p.Path, Language: p.Language,
		Technologies: p.Technologies, Tags: make([]dto.ProjectTag, 0, len(p.Tags)),
		Source: string(p.Source), Status: string(p.Status), Favorite: p.Favorite, IsGit: p.IsGit,
		CreatedAt: p.CreatedAt, LastOpenedAt: p.LastOpenedAt, LastModifiedAt: p.LastModifiedAt,
		Submodules: p.Submodules, Description: p.Description, VolumeID: p.VolumeID,
	}
	if p.Workspace.Kind != "" {
		out.Workspace = &dto.ProjectWorkspace{Kind: p.Workspace.Kind, Modules: p.Workspace.Modules}
	}
	for _, t := range p.Tags {
		out.Tags = append(out.Tags, dto.ProjectTag{ID: t.ID, Name: t.Name, Color: t.Color})
	}
	if g := p.Git; g != nil {
		out.Git = &dto.ProjectGit{
			Kind: g.Kind, Branch: g.Branch, Detached: g.Detached, Unborn: g.Unborn, Upstream: g.Upstream,
			HasAheadBehind: g.HasAheadBehind, Ahead: g.Ahead, Behind: g.Behind, Staged: g.Staged,
			Unstaged: g.Unstaged, Untracked: g.Untracked, Conflicts: g.Conflicts,
			CheckedAt: g.CheckedAt, ErrorCode: g.ErrorCode,
			LastCommitAt: g.LastCommitAt, LastCommitSubject: g.LastCommitSubject, LastCommitAuthor: g.LastCommitAuthor,
		}
	}
	if r := p.Remote; r != nil {
		out.Remote = &dto.ProjectRemote{
			Provider: r.Provider, Host: r.Host, Owner: r.Owner, Repo: r.Repo, GitHub: r.IsGitHub(), Clones: r.Clones,
		}
	}
	return out
}
