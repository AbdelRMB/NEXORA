package app

import (
	"runtime"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
)

// AppService exposes general information about the application to the
// frontend. It holds no state and performs no I/O.
type AppService struct{}

// NewAppService returns a ready-to-bind AppService.
func NewAppService() *AppService {
	return &AppService{}
}

// Info returns the version and platform of the running application.
func (s *AppService) Info() dto.AppInfo {
	return dto.AppInfo{
		Version:   core.Version,
		Commit:    core.Commit,
		OS:        runtime.GOOS,
		Arch:      runtime.GOARCH,
		GoVersion: runtime.Version(),
	}
}
