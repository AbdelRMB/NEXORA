package projects

import (
	"context"
	"database/sql"
	"encoding/json"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// ActivityKind is what happened. The interface translates it: no sentence
// is stored.
type ActivityKind string

// Activity kinds.
const (
	ActivityOpened   ActivityKind = "opened"   // opened in an editor or the file explorer
	ActivityTerminal ActivityKind = "terminal" // a terminal was opened in the project
	ActivityCommit   ActivityKind = "commit"
)

// ActivityRetention is how long the activity is kept.
const ActivityRetention = 90 * 24 * time.Hour

// Activity is one event of a project.
type Activity struct {
	ID         string
	Kind       ActivityKind
	Params     map[string]string // e.g. the editor or the shell
	OccurredAt int64             // Unix milliseconds
}

// RecordActivity writes an event of a project.
func (r *Repository) RecordActivity(ctx context.Context, projectID string, kind ActivityKind, params map[string]string) error {
	data, err := json.Marshal(params)
	if err != nil {
		return core.E(core.CodeInternal, err)
	}
	return db.Err(r.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.InsertActivity(ctx, sqlc.InsertActivityParams{
			ID: string(core.NewID()), Kind: string(kind), ProjectID: sql.NullString{String: projectID, Valid: true},
			Summary: string(kind), MetadataJson: sql.NullString{String: string(data), Valid: true}, OccurredAt: r.now(),
		})
	}))
}

// ListActivity returns the latest events of a project, newest first.
func (r *Repository) ListActivity(ctx context.Context, projectID string, limit int) ([]Activity, error) {
	if limit <= 0 || limit > 200 {
		limit = 50
	}
	rows, err := r.db.Read().ListProjectActivity(ctx, sqlc.ListProjectActivityParams{
		ProjectID: sql.NullString{String: projectID, Valid: true}, Limit: int64(limit),
	})
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]Activity, 0, len(rows))
	for _, row := range rows {
		a := Activity{ID: row.ID, Kind: ActivityKind(row.Kind), OccurredAt: row.OccurredAt, Params: map[string]string{}}
		_ = json.Unmarshal([]byte(row.MetadataJson), &a.Params)
		out = append(out, a)
	}
	return out, nil
}

// PurgeActivity deletes the events older than ActivityRetention and
// returns how many.
func (r *Repository) PurgeActivity(ctx context.Context) (int64, error) {
	var n int64
	err := r.db.Tx(ctx, func(q *sqlc.Queries) error {
		var err error
		n, err = q.PurgeActivity(ctx, core.UnixMilli(r.clock.Now().Add(-ActivityRetention)))
		return err
	})
	return n, db.Err(err)
}

// MarkOpened records that a project was opened (editor, file explorer).
func (r *Repository) MarkOpened(ctx context.Context, id string, params map[string]string) error {
	if err := r.exec(ctx, func(q *sqlc.Queries) (int64, error) {
		return q.SetProjectOpened(ctx, sqlc.SetProjectOpenedParams{LastOpenedAt: sql.NullInt64{Int64: r.now(), Valid: true}, ID: id})
	}); err != nil {
		return err
	}
	return r.RecordActivity(ctx, id, ActivityOpened, params)
}
