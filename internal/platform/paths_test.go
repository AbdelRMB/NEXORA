package platform

import (
	"os"
	"path/filepath"
	"testing"
)

func TestResolvePathsOverride(t *testing.T) {
	t.Parallel()

	root := t.TempDir()
	paths, err := ResolvePaths(func(key string) string {
		if key == EnvDataDir {
			return root
		}
		return ""
	})
	if err != nil {
		t.Fatal(err)
	}

	want := Paths{
		Data:    filepath.Join(root, "data"),
		Backups: filepath.Join(root, "backups"),
		Logs:    filepath.Join(root, "logs"),
		Cache:   filepath.Join(root, "cache"),
	}
	if paths != want {
		t.Fatalf("paths = %+v, want %+v", paths, want)
	}
	if got := paths.DatabaseFile(); got != filepath.Join(root, "data", "nexora.db") {
		t.Errorf("DatabaseFile = %q", got)
	}

	if err := paths.Ensure(); err != nil {
		t.Fatal(err)
	}
	for _, dir := range []string{want.Data, want.Backups, want.Logs, want.Cache} {
		if info, err := os.Stat(dir); err != nil || !info.IsDir() {
			t.Errorf("%s was not created: %v", dir, err)
		}
	}
}

func TestResolvePathsDefault(t *testing.T) {
	t.Parallel()

	paths, err := ResolvePaths(func(string) string { return "" })
	if err != nil {
		t.Fatal(err)
	}
	for name, dir := range map[string]string{"data": paths.Data, "logs": paths.Logs} {
		if filepath.Base(filepath.Dir(dir)) != AppDirName {
			t.Errorf("%s dir %q is not inside a %s folder", name, dir, AppDirName)
		}
	}
}
