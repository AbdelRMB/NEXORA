package platform

import (
	"os"
	"path/filepath"
	"runtime"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func TestCurrentOS(t *testing.T) {
	info := CurrentOS()
	if info.OS != runtime.GOOS || info.Arch != runtime.GOARCH {
		t.Fatalf("unexpected %+v", info)
	}
	if runtime.GOOS == "windows" && info.Build == 0 {
		t.Fatal("Windows build number missing")
	}
	if (OSInfo{OS: "windows", Build: 17134}).SupportsConPTY() {
		t.Fatal("1803 has no ConPTY")
	}
}

func TestVolumesIncludeTheTempFolder(t *testing.T) {
	volumes, err := Volumes()
	if err != nil {
		t.Fatal(err)
	}
	tmp := t.TempDir()
	found := false
	for _, v := range volumes {
		if v.Ready && len(tmp) >= len(v.Root) && (filepath.VolumeName(tmp)+`\` == v.Root || runtime.GOOS != "windows") {
			found = true
			if v.Total == 0 {
				t.Errorf("volume %s has no size", v.Root)
			}
		}
	}
	if !found {
		t.Fatalf("no ready volume for %s in %+v", tmp, volumes)
	}
}

func TestRunInBackground(t *testing.T) {
	ran := false
	RunInBackground(func() { ran = true })
	if !ran {
		t.Fatal("fn not called")
	}
}

func TestIdentifyFileFollowsLinks(t *testing.T) {
	dir := t.TempDir()
	target := filepath.Join(dir, "target")
	if err := os.Mkdir(target, 0o700); err != nil {
		t.Fatal(err)
	}
	a, err := IdentifyFile(target)
	if err != nil {
		t.Fatal(err)
	}
	other, err := IdentifyFile(dir)
	if err != nil || other == a {
		t.Fatalf("distinct folders share an id: %v", err)
	}
	link := filepath.Join(dir, "link")
	if err := os.Symlink(target, link); err != nil {
		t.Skipf("symlinks unavailable: %v", err)
	}
	b, err := IdentifyFile(link)
	if err != nil || a != b {
		t.Fatalf("link id %v differs from target %v (%v)", b, a, err)
	}
	attrs, err := Attributes(link)
	if err != nil || !attrs.ReparsePoint {
		t.Fatalf("link not reported as reparse point: %+v %v", attrs, err)
	}
	if _, err := IdentifyFile(filepath.Join(dir, "missing")); core.CodeOf(err) != core.CodePathNotFound {
		t.Fatalf("missing: %v", err)
	}
}
