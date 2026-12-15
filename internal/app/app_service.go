package app

import (
	"runtime"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// AppService exposes general information about the application to the
// frontend. It takes no input and performs no I/O.
//
//nolint:revive // the name is what the frontend sees in the generated bindings
type AppService struct {
	paths platform.Paths
}

// NewAppService returns a ready-to-bind AppService.
func NewAppService(paths platform.Paths) *AppService {
	return &AppService{paths: paths}
}

// Info returns the version, platform and data directories of the running
// application.
func (s *AppService) Info() dto.AppInfo {
	return dto.AppInfo{
		Version:   core.Version,
		Commit:    core.Commit,
		OS:        runtime.GOOS,
		Arch:      runtime.GOARCH,
		GoVersion: runtime.Version(),
		Paths: dto.AppPaths{
			Data:  s.paths.Data,
			Logs:  s.paths.Logs,
			Cache: s.paths.Cache,
		},
	}
}
