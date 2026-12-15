package app

import (
	"runtime"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func TestAppServiceInfo(t *testing.T) {
	t.Parallel()

	info := NewAppService().Info()

	if info.Version != core.Version {
		t.Errorf("Version = %q, want %q", info.Version, core.Version)
	}
	if info.Commit != core.Commit {
		t.Errorf("Commit = %q, want %q", info.Commit, core.Commit)
	}
	if info.OS != runtime.GOOS {
		t.Errorf("OS = %q, want %q", info.OS, runtime.GOOS)
	}
	if info.Arch != runtime.GOARCH {
		t.Errorf("Arch = %q, want %q", info.Arch, runtime.GOARCH)
	}
	if info.GoVersion == "" {
		t.Error("GoVersion is empty")
	}
}
