package app

import (
	"context"
	"log/slog"
	"os"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/editors"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// EventProjectOpened is published when a project was opened in an editor
// or the file explorer.
const EventProjectOpened core.EventName = "projects.opened"

// ProjectOpened is the payload of EventProjectOpened.
type ProjectOpened struct {
	ProjectID string `json:"projectId"`
}

// projectActions are what the changes of the catalogue need.
type projectActions struct {
	discovery *discovery.Service
	bus       *core.Bus
	// editors lists the installed editors and gives the default one.
	editors func() ([]editors.Editor, string)
	launch  editors.Launcher
	reveal  func(string) error
}

func checkIDs(ids []string) error {
	if len(ids) == 0 || len(ids) > projects.MaxBatch {
		return core.E(core.CodeInvalidArgument, nil, "field", "ids")
	}
	for _, id := range ids {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
	}
	return nil
}

func (s *ProjectsService) need() (*projectActions, error) {
	if s.actions == nil {
		return nil, core.E(core.CodeInternal, nil)
	}
	return s.actions, nil
}

// Update replaces the editable metadata of a project.
func (s *ProjectsService) Update(ctx context.Context, id string, m dto.ProjectMetadata) error {
	return invokeErr(ctx, s.logger, "ProjectsService.Update", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.repo.Update(ctx, id, projects.Metadata{
			DisplayName: m.DisplayName, Description: m.Description, Notes: m.Notes, Editor: m.Editor,
			Color: m.Color, Icon: m.Icon,
		})
	})
}

// SetFavorites marks several projects as favorites, or not.
func (s *ProjectsService) SetFavorites(ctx context.Context, ids []string, favorite bool) error {
	return invokeErr(ctx, s.logger, "ProjectsService.SetFavorites", func(ctx context.Context) error {
		if err := checkIDs(ids); err != nil {
			return err
		}
		for _, id := range ids {
			if err := s.repo.SetFavorite(ctx, id, favorite); err != nil {
				return err
			}
		}
		if s.onFavoriteChanged != nil {
			s.onFavoriteChanged()
		}
		return nil
	})
}

// SetStatus archives (hidden from the default views, still searchable),
// hides (only in "Hidden") or restores (active) projects. Missing projects
// keep their status.
func (s *ProjectsService) SetStatus(ctx context.Context, ids []string, status string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.SetStatus", func(ctx context.Context) error {
		if err := checkIDs(ids); err != nil {
			return err
		}
		for _, id := range ids {
			if err := s.repo.SetStatus(ctx, id, projects.Status(status)); err != nil && core.CodeOf(err) != core.CodeNotFound {
				return err
			}
		}
		return nil
	})
}

// Remove takes projects out of NEXORA. The folders on the disk are never
// touched. With forget, their paths are recorded so that scans do not
// import them again.
func (s *ProjectsService) Remove(ctx context.Context, ids []string, forget bool) error {
	return invokeErr(ctx, s.logger, "ProjectsService.Remove", func(ctx context.Context) error {
		if err := checkIDs(ids); err != nil {
			return err
		}
		a, err := s.need()
		if err != nil {
			return err
		}
		for _, id := range ids {
			if forget {
				err = a.discovery.IgnoreProject(ctx, id)
			} else {
				err = s.repo.Remove(ctx, id)
			}
			if err != nil {
				return err
			}
		}
		s.logger.Info("projects removed", slog.Int("count", len(ids)), slog.Bool("forget", forget))
		return nil
	})
}

// Relocate points a missing project to the folder it moved to.
func (s *ProjectsService) Relocate(ctx context.Context, id, path string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.Relocate", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		a, err := s.need()
		if err != nil {
			return err
		}
		return a.discovery.Relocate(ctx, id, path)
	})
}

// Tags lists the tags with their number of projects.
func (s *ProjectsService) Tags(ctx context.Context) ([]dto.Tag, error) {
	return invoke(ctx, s.logger, "ProjectsService.Tags", func(ctx context.Context) ([]dto.Tag, error) {
		list, err := s.repo.ListTags(ctx)
		if err != nil {
			return nil, err
		}
		out := make([]dto.Tag, 0, len(list))
		for _, t := range list {
			out = append(out, dto.Tag{ID: t.ID, Name: t.Name, Color: t.Color, Projects: t.Projects})
		}
		return out, nil
	})
}

// CreateTag creates a tag (or returns the one with this name) and gives it
// to the projects ids (none: only created).
func (s *ProjectsService) CreateTag(ctx context.Context, name, color string, ids []string) (dto.Tag, error) {
	return invoke(ctx, s.logger, "ProjectsService.CreateTag", func(ctx context.Context) (dto.Tag, error) {
		tag, err := s.repo.CreateTag(ctx, name, color)
		if err != nil {
			return dto.Tag{}, err
		}
		if len(ids) > 0 {
			if err := checkIDs(ids); err != nil {
				return dto.Tag{}, err
			}
			if err := s.repo.TagProjects(ctx, ids, tag.ID, true); err != nil {
				return dto.Tag{}, err
			}
		}
		return dto.Tag{ID: tag.ID, Name: tag.Name, Color: tag.Color, Projects: len(ids)}, nil
	})
}

// UpdateTag renames or recolours a tag for every project.
func (s *ProjectsService) UpdateTag(ctx context.Context, id, name, color string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.UpdateTag", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.repo.UpdateTag(ctx, id, name, color)
	})
}

// DeleteTag deletes a tag and removes it from its projects.
func (s *ProjectsService) DeleteTag(ctx context.Context, id string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.DeleteTag", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		return s.repo.DeleteTag(ctx, id)
	})
}

// MergeTags gives the projects of source the tag target, then deletes
// source.
func (s *ProjectsService) MergeTags(ctx context.Context, source, target string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.MergeTags", func(ctx context.Context) error {
		if err := checkIDs([]string{source, target}); err != nil {
			return err
		}
		return s.repo.MergeTags(ctx, source, target)
	})
}

// SetTag adds (or removes) a tag to projects.
func (s *ProjectsService) SetTag(ctx context.Context, ids []string, tagID string, add bool) error {
	return invokeErr(ctx, s.logger, "ProjectsService.SetTag", func(ctx context.Context) error {
		if err := checkIDs(append([]string{tagID}, ids...)); err != nil {
			return err
		}
		return s.repo.TagProjects(ctx, ids, tagID, add)
	})
}

// Editors lists the editors installed on the computer, the default first
// marked.
func (s *ProjectsService) Editors(ctx context.Context) ([]dto.Editor, error) {
	return invoke(ctx, s.logger, "ProjectsService.Editors", func(context.Context) ([]dto.Editor, error) {
		a, err := s.need()
		if err != nil {
			return nil, err
		}
		list, preferred := a.editors()
		chosen, _ := editors.Pick(list, preferred)
		out := make([]dto.Editor, 0, len(list))
		for _, e := range list {
			out = append(out, dto.Editor{ID: e.ID, Name: e.Name, Kind: string(e.Kind), Default: e.ID == chosen.ID})
		}
		return out, nil
	})
}

// Open opens a project: "editor" in its editor (the project's, else the
// default one), "explorer" in the file explorer. It records the opening.
// The folder must exist; nothing but the editor or the explorer is run.
func (s *ProjectsService) Open(ctx context.Context, id, target string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.Open", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		a, err := s.need()
		if err != nil {
			return err
		}
		p, err := s.repo.Get(ctx, id)
		if err != nil {
			return err
		}
		if info, err := os.Stat(p.Path); err != nil || !info.IsDir() {
			return core.E(core.CodePathNotFound, err, "path", p.Path)
		}
		params := map[string]string{"target": target}
		switch target {
		case "explorer":
			if err := a.reveal(p.Path); err != nil {
				return core.E(core.CodeUnsupportedPlatform, err)
			}
		case "editor":
			list, preferred := a.editors()
			if p.Editor != "" {
				preferred = p.Editor
			}
			e, ok := editors.Pick(list, preferred)
			if !ok {
				return core.E(core.CodeEditorNotFound, nil)
			}
			if err := editors.Open(a.launch, e, editors.Target{Folder: p.Path}); err != nil {
				return err
			}
			params["editor"] = e.Name
		default:
			return core.E(core.CodeInvalidArgument, nil, "field", "target")
		}
		if err := s.repo.MarkOpened(ctx, id, params); err != nil {
			return err
		}
		a.bus.Publish(ctx, EventProjectOpened, ProjectOpened{ProjectID: id})
		return nil
	})
}

// OpenFile opens a file of a project in the editor of the project (a file
// in conflict, a changed file).
func (s *ProjectsService) OpenFile(ctx context.Context, id, rel string) error {
	return invokeErr(ctx, s.logger, "ProjectsService.OpenFile", func(ctx context.Context) error {
		if _, err := core.ParseID(id); err != nil {
			return err
		}
		a, err := s.need()
		if err != nil {
			return err
		}
		p, err := s.repo.Get(ctx, id)
		if err != nil {
			return err
		}
		guard, err := pathguard.New(p.Path)
		if err != nil {
			return err
		}
		file, err := guard.Join(p.Path, rel)
		if err != nil {
			return err
		}
		list, preferred := a.editors()
		if p.Editor != "" {
			preferred = p.Editor
		}
		e, ok := editors.Pick(list, preferred)
		if !ok {
			return core.E(core.CodeEditorNotFound, nil)
		}
		return editors.Open(a.launch, e, editors.Target{Folder: p.Path, File: file})
	})
}

// Activity returns the latest events of a project, newest first.
func (s *ProjectsService) Activity(ctx context.Context, id string) ([]dto.Activity, error) {
	return invoke(ctx, s.logger, "ProjectsService.Activity", func(ctx context.Context) ([]dto.Activity, error) {
		if _, err := core.ParseID(id); err != nil {
			return nil, err
		}
		list, err := s.repo.ListActivity(ctx, id, 30)
		if err != nil {
			return nil, err
		}
		out := make([]dto.Activity, 0, len(list))
		for _, a := range list {
			out = append(out, dto.Activity{ID: a.ID, Kind: string(a.Kind), Params: a.Params, OccurredAt: a.OccurredAt})
		}
		return out, nil
	})
}
