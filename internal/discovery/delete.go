package discovery

import (
	"context"
	"errors"
	"os"
	"path/filepath"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// Reasons of CodeProjectDeleteRefused.
const (
	refuseVolumeRoot      = "volumeRoot"
	refuseProtectedFolder = "protectedFolder"
	refuseNotRepository   = "notRepository"
	refuseLink            = "link"
)

func refuse(reason, path string) error {
	return core.E(core.CodeProjectDeleteRefused, nil, "reason", reason, "path", path)
}

// trash moves a folder to the recycle bin; replaced in tests.
var trash = platform.MoveToTrash

// DeleteFromDisk moves the folder of a known repository to the recycle bin
// and removes the project from the catalogue. Only folders recorded by a
// scan or added by the user can be deleted. A discovered folder must be a
// Git repository; no folder may be a drive, the user profile, a parent of
// it, or a folder of NEXORA.
func (s *Service) DeleteFromDisk(ctx context.Context, id string) error {
	p, err := s.cfg.DB.Read().GetProjectPath(ctx, id)
	if err != nil {
		return db.Err(err)
	}
	path, err := pathguard.Clean(p.Path)
	if err != nil {
		return err
	}
	if err := s.checkDeletable(path, p.Source != SourceManual); err != nil {
		return err
	}
	switch err := trash(path); {
	case errors.Is(err, platform.ErrTrashAborted):
		return core.E(core.CodeCancelled, err)
	case errors.Is(err, platform.ErrTrashUnsupported):
		return core.E(core.CodeUnsupportedPlatform, err)
	case err != nil:
		return core.E(core.CodeTrashFailed, err, "path", path)
	}
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.DeleteProject(ctx, id)
	}))
}

func (s *Service) checkDeletable(path string, requireRepository bool) error {
	if filepath.Dir(path) == path {
		return refuse(refuseVolumeRoot, path)
	}
	// The user profile itself and its parents are never deleted; projects
	// inside it can be.
	if s.cfg.Home != "" && pathguard.Within(path, s.cfg.Home) {
		return refuse(refuseProtectedFolder, path)
	}
	// NEXORA's own folders: neither them, their parents nor their content.
	for _, dir := range s.cfg.AppDirs {
		if dir != "" && (pathguard.Within(path, dir) || pathguard.Within(dir, path)) {
			return refuse(refuseProtectedFolder, path)
		}
	}
	info, err := os.Lstat(path)
	if err != nil {
		return core.E(core.CodePathNotFound, err, "path", path)
	}
	if info.Mode()&os.ModeSymlink != 0 || info.Mode()&os.ModeIrregular != 0 {
		return refuse(refuseLink, path)
	}
	if !info.IsDir() {
		return core.E(core.CodePathNotFound, nil, "path", path)
	}
	if attrs, err := platform.Attributes(path); err == nil && attrs.ReparsePoint {
		return refuse(refuseLink, path)
	}
	if _, err := os.Lstat(filepath.Join(path, ".git")); requireRepository && err != nil {
		return refuse(refuseNotRepository, path)
	}
	return nil
}
