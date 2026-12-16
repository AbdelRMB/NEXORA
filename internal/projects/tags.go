package projects

import (
	"context"
	"database/sql"
	"errors"
	"strings"
	"unicode/utf8"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// TagInfo is a tag with the number of its projects.
type TagInfo struct {
	Tag
	Projects int
}

// maxTagName bounds a tag name, in characters.
const maxTagName = 40

// MaxBatch bounds the projects changed by one call.
const MaxBatch = 1000

func cleanTag(name, color string) (string, string, error) {
	name = strings.Join(strings.Fields(name), " ")
	if name == "" || utf8.RuneCountInString(name) > maxTagName {
		return "", "", invalidField("name")
	}
	color = strings.ToLower(strings.TrimSpace(color))
	if color != "" && !isColor(color) {
		return "", "", invalidField("color")
	}
	return name, color, nil
}

// ListTags returns the tags, by name, with their number of projects.
func (r *Repository) ListTags(ctx context.Context) ([]TagInfo, error) {
	rows, err := r.db.Read().ListTags(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]TagInfo, 0, len(rows))
	for _, t := range rows {
		out = append(out, TagInfo{Tag: Tag{ID: t.ID, Name: t.Name, Color: t.Color}, Projects: int(t.Projects)})
	}
	return out, nil
}

// CreateTag creates a tag, or returns the existing one with the same name
// (case ignored).
func (r *Repository) CreateTag(ctx context.Context, name, color string) (Tag, error) {
	name, color, err := cleanTag(name, color)
	if err != nil {
		return Tag{}, err
	}
	var tag Tag
	err = r.db.Tx(ctx, func(q *sqlc.Queries) error {
		if id, err := q.GetTagIDByName(ctx, name); err == nil {
			tag = Tag{ID: id, Name: name, Color: color}
			return nil
		} else if !errors.Is(err, sql.ErrNoRows) {
			return err
		}
		tag = Tag{ID: string(core.NewID()), Name: name, Color: color}
		return q.InsertTag(ctx, sqlc.InsertTagParams{ID: tag.ID, Name: name, Color: optional(color)})
	})
	return tag, db.Err(err)
}

// UpdateTag renames or recolours a tag, for every project. A name taken by
// another tag gives TAG_NAME_TAKEN: merge them instead.
func (r *Repository) UpdateTag(ctx context.Context, id, name, color string) error {
	name, color, err := cleanTag(name, color)
	if err != nil {
		return err
	}
	return db.Err(r.db.Tx(ctx, func(q *sqlc.Queries) error {
		if other, err := q.GetTagIDByName(ctx, name); err == nil && other != id {
			return core.E(core.CodeTagNameTaken, nil, "name", name)
		}
		n, err := q.UpdateTag(ctx, sqlc.UpdateTagParams{Name: name, Color: optional(color), ID: id})
		if err != nil {
			return err
		}
		if n == 0 {
			return core.E(core.CodeNotFound, nil, "tag", id)
		}
		return nil
	}))
}

// DeleteTag deletes a tag and removes it from its projects.
func (r *Repository) DeleteTag(ctx context.Context, id string) error {
	return r.exec(ctx, func(q *sqlc.Queries) (int64, error) { return q.DeleteTag(ctx, id) })
}

// MergeTags gives the projects of source the tag target, then deletes
// source.
func (r *Repository) MergeTags(ctx context.Context, source, target string) error {
	if source == target {
		return invalidField("target")
	}
	return db.Err(r.db.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.MoveTagProjects(ctx, sqlc.MoveTagProjectsParams{Target: target, Source: source}); err != nil {
			return err
		}
		n, err := q.DeleteTag(ctx, source)
		if err != nil {
			return err
		}
		if n == 0 {
			return core.E(core.CodeNotFound, nil, "tag", source)
		}
		return nil
	}))
}

// TagProjects adds (or removes, with add false) a tag to projects.
func (r *Repository) TagProjects(ctx context.Context, projectIDs []string, tagID string, add bool) error {
	if len(projectIDs) == 0 || len(projectIDs) > MaxBatch {
		return invalidField("projectIds")
	}
	return db.Err(r.db.Tx(ctx, func(q *sqlc.Queries) error {
		for _, id := range projectIDs {
			var err error
			if add {
				err = q.AddProjectTag(ctx, sqlc.AddProjectTagParams{ProjectID: id, TagID: tagID})
			} else {
				err = q.RemoveProjectTag(ctx, sqlc.RemoveProjectTagParams{ProjectID: id, TagID: tagID})
			}
			if err != nil {
				return err
			}
		}
		return nil
	}))
}
