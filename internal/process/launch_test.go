package process

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func TestLaunchRunsDetached(t *testing.T) {
	exe, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	t.Setenv(helperEnv, "touch")
	t.Setenv("ELECTRON_RUN_AS_NODE", "1")
	dir := t.TempDir()
	marker := filepath.Join(dir, "launched.txt")
	if err := NewRunner(nil).Launch(LaunchCmd{Program: exe, Args: []string{marker}, Dir: dir}); err != nil {
		t.Fatal(err)
	}
	deadline := time.Now().Add(10 * time.Second)
	for {
		b, err := os.ReadFile(marker) //nolint:gosec // test file
		if err == nil && len(b) > 0 {
			wd, electron, _ := strings.Cut(string(b), "|")
			if !strings.EqualFold(filepath.Clean(wd), filepath.Clean(dir)) || electron != "" {
				t.Errorf("working dir %q, ELECTRON_RUN_AS_NODE %q", wd, electron)
			}
			return
		}
		if time.Now().After(deadline) {
			t.Fatal("the launched program did not run")
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func TestLaunchRefusesUnsafePrograms(t *testing.T) {
	r := NewRunner(nil)
	dir := t.TempDir()
	script := filepath.Join(dir, "x.cmd")
	if err := os.WriteFile(script, []byte("@echo off"), 0o600); err != nil {
		t.Fatal(err)
	}
	cases := map[string]LaunchCmd{
		"relative": {Program: "notepad.exe"},
		"missing":  {Program: filepath.Join(dir, "missing.exe")},
		"folder":   {Program: dir},
	}
	if isWindows {
		cases["batch file"] = LaunchCmd{Program: script}
	}
	for name, c := range cases {
		err := r.Launch(c)
		if code := core.CodeOf(err); code != core.CodeInvalidArgument && code != core.CodeProcessNotFound {
			t.Errorf("%s: err = %v", name, err)
		}
	}
}
