package discovery

import (
	"context"
	"database/sql"
	"encoding/json"
	"log/slog"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// EventLanguagesDetected is published after DetectLanguages updated
// projects.
const EventLanguagesDetected core.EventName = "discovery.languagesDetected"

// LanguagesDetected is the payload of EventLanguagesDetected.
type LanguagesDetected struct {
	Count int `json:"count"`
}

// LanguageRefresh is how long a detected language is kept before being
// computed again.
const LanguageRefresh = 7 * 24 * time.Hour

// DetectLanguages guesses the language of up to limit projects never
// examined (or examined more than LanguageRefresh ago), favourites and
// recently opened ones first, from a bounded sample of their files. It
// returns the number of projects examined.
func (s *Service) DetectLanguages(ctx context.Context, limit int) (int, error) {
	now := s.cfg.Clock.Now()
	rows, err := s.cfg.DB.Read().ListLanguageCandidates(ctx, sqlc.ListLanguageCandidatesParams{
		Before: sql.NullInt64{Int64: now.Add(-LanguageRefresh).UnixMilli(), Valid: true}, Max: int64(limit),
	})
	if err != nil {
		return 0, db.Err(err)
	}
	done := 0
	for _, row := range rows {
		if err := ctx.Err(); err != nil {
			break
		}
		var techs []string
		_ = json.Unmarshal([]byte(row.TechnologiesJson), &techs)
		sample := projects.SampleLanguage(row.Path, techs, projects.SampleLimits{})
		err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
			return q.SetDetectedLanguage(ctx, sqlc.SetDetectedLanguageParams{
				Language:  sql.NullString{String: sample.Language, Valid: sample.Language != ""},
				CheckedAt: sql.NullInt64{Int64: s.cfg.Clock.Now().UnixMilli(), Valid: true}, ID: row.ID,
			})
		})
		if err != nil {
			return done, db.Err(err)
		}
		if sample.Modified > 0 {
			if err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
				return q.SetProjectModified(ctx, sqlc.SetProjectModifiedParams{ModifiedAt: sample.Modified, ID: row.ID})
			}); err != nil {
				return done, db.Err(err)
			}
		}
		done++
	}
	if done > 0 {
		s.logger.Info("languages detected", slog.Int("projects", done))
		s.cfg.Bus.Publish(ctx, EventLanguagesDetected, LanguagesDetected{Count: done})
	}
	return done, nil
}
