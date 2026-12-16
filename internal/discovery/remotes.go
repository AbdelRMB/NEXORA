package discovery

import (
	"context"
	"database/sql"
	"errors"
	"slices"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github/remoteurl"
)

// EventRemotesChanged is published when the saved remotes of a repository
// changed. Payload: RemotesChanged.
const EventRemotesChanged core.EventName = "git.remotesChanged"

// RemotesChanged is the payload of EventRemotesChanged.
type RemotesChanged struct {
	ProjectID string `json:"projectId"`
}

// SyncRemotes saves the remotes git reports for a project ("git remote -v",
// rewrites applied), when they differ from the saved ones, and announces
// the change. It reports whether something changed.
func (s *Service) SyncRemotes(ctx context.Context, projectID string, remotes []git.Remote) (bool, error) {
	repoID, err := s.cfg.DB.Read().GetGitRepositoryID(ctx, projectID)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, db.Err(err)
	}
	saved, err := s.cfg.DB.Read().ListGitRemotes(ctx, repoID)
	if err != nil {
		return false, db.Err(err)
	}
	infos := remoteInfos(remotes)
	if sameRemotes(saved, infos) {
		return false, nil
	}
	err = s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeleteGitRemotes(ctx, repoID); err != nil {
			return err
		}
		return insertRemotes(ctx, q, repoID, infos)
	})
	if err != nil {
		return false, db.Err(err)
	}
	s.cfg.Bus.Publish(ctx, EventRemotesChanged, RemotesChanged{ProjectID: projectID})
	return true, nil
}

// remoteInfos parses the remotes; "origin", or else the first one, is the
// primary remote.
func remoteInfos(remotes []git.Remote) []RemoteInfo {
	primary := slices.IndexFunc(remotes, func(r git.Remote) bool { return r.Name == "origin" })
	if primary < 0 && len(remotes) > 0 {
		primary = 0
	}
	infos := make([]RemoteInfo, 0, len(remotes))
	for i, r := range remotes {
		ri := RemoteInfo{Name: r.Name, Primary: i == primary, FetchURL: r.FetchURL}
		if parsed, err := remoteurl.Parse(r.FetchURL); err == nil {
			ri.Parsed, ri.FetchURL = parsed, parsed.Sanitized
		} else {
			ri.Parsed = remoteurl.Remote{Provider: remoteurl.ProviderOther}
		}
		if r.PushURL != "" {
			if parsed, err := remoteurl.Parse(r.PushURL); err == nil {
				ri.PushURL = parsed.Sanitized
			}
		}
		infos = append(infos, ri)
	}
	return infos
}

func sameRemotes(saved []sqlc.ListGitRemotesRow, infos []RemoteInfo) bool {
	if len(saved) != len(infos) {
		return false
	}
	byName := map[string]RemoteInfo{}
	for _, r := range infos {
		byName[r.Name] = r
	}
	for _, s := range saved {
		r, ok := byName[s.Name]
		if !ok || r.FetchURL != s.FetchUrl || r.PushURL != s.PushUrl {
			return false
		}
	}
	return true
}

func insertRemotes(ctx context.Context, q *sqlc.Queries, repoID string, remotes []RemoteInfo) error {
	for _, rm := range remotes {
		p := rm.Parsed
		if err := q.InsertGitRemote(ctx, sqlc.InsertGitRemoteParams{
			ID: string(core.NewID()), RepositoryID: repoID, Name: rm.Name, FetchUrl: rm.FetchURL,
			PushUrl: nullString(rm.PushURL), Provider: string(p.Provider), Host: nullString(p.Host),
			Owner: nullString(p.Owner), RepoName: nullString(p.Name), RepoKey: nullString(p.Key()),
			IsPrimary: boolInt(rm.Primary),
		}); err != nil {
			return err
		}
	}
	return nil
}
