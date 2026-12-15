package app

import (
	"runtime"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

func TestAppServiceInfo(t *testing.T) {
	t.Parallel()

	paths := platform.Paths{Data: "d", Backups: "b", Logs: "l", Cache: "c"}
	info := NewAppService(paths, nil).Info()

	if info.Version != core.Version || info.Commit != core.Commit {
		t.Errorf("version = %q/%q, want %q/%q", info.Version, info.Commit, core.Version, core.Commit)
	}
	if info.OS != runtime.GOOS || info.Arch != runtime.GOARCH {
		t.Errorf("platform = %s/%s, want %s/%s", info.OS, info.Arch, runtime.GOOS, runtime.GOARCH)
	}
	if info.GoVersion == "" {
		t.Error("GoVersion is empty")
	}
	if info.Paths.Data != "d" || info.Paths.Logs != "l" || info.Paths.Cache != "c" {
		t.Errorf("paths = %+v", info.Paths)
	}
}
