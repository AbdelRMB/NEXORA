package git

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// newRealGit returns a Git that runs the installed git, or skips the test.
func newRealGit(t *testing.T) *Git {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("git is not installed")
	}
	// The user's configuration must not change the results.
	t.Setenv("GIT_CONFIG_GLOBAL", os.DevNull)
	t.Setenv("GIT_CONFIG_NOSYSTEM", "1")
	return New(process.NewRunner(nil), nil)
}

func gitCmd(t *testing.T, dir string, args ...string) {
	t.Helper()
	full := append([]string{"-c", "init.defaultBranch=main", "-c", "user.name=Test", "-c", "user.email=test@example.com"}, args...)
	cmd := exec.Command("git", full...)
	cmd.Dir = dir
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
}

func TestStatusWithRealGit(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	info, err := g.Detect(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if !info.Version.AtLeast(MinVersion) || !filepath.IsAbs(info.Path) {
		t.Fatalf("info = %+v", info)
	}

	dir := t.TempDir()
	gitCmd(t, dir, "init", "-q")
	empty, err := g.Status(ctx, dir)
	if err != nil {
		t.Fatal(err)
	}
	if !empty.Head.Unborn || empty.Head.Branch != "main" || !empty.Clean() {
		t.Errorf("empty repository = %+v", empty)
	}

	if err := os.WriteFile(filepath.Join(dir, "a b.txt"), []byte("a"), 0o600); err != nil {
		t.Fatal(err)
	}
	gitCmd(t, dir, "add", ".")
	gitCmd(t, dir, "commit", "-qm", "init")
	if err := os.WriteFile(filepath.Join(dir, "a b.txt"), []byte("b"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "new.txt"), []byte("n"), 0o600); err != nil {
		t.Fatal(err)
	}
	status, err := g.Status(ctx, dir)
	if err != nil {
		t.Fatal(err)
	}
	c := status.Counts()
	if status.Head.Unborn || status.Head.Commit == "" || c.Unstaged != 1 || c.Untracked != 1 || c.Staged != 0 {
		t.Errorf("status = %+v, counts = %+v", status, c)
	}

	gitCmd(t, dir, "checkout", "-q", "--detach")
	detached, err := g.Status(ctx, dir)
	if err != nil {
		t.Fatal(err)
	}
	if !detached.Head.Detached || detached.Head.Branch != "" {
		t.Errorf("detached = %+v", detached.Head)
	}

	if _, err := g.Status(ctx, t.TempDir()); core.CodeOf(err) != core.CodeGitNotARepo {
		t.Errorf("status of a plain folder: %v, want GIT_NOT_A_REPO", err)
	}
}

func TestDetectWithoutGit(t *testing.T) {
	t.Setenv("PATH", t.TempDir())
	g := New(process.NewRunner(nil), nil)
	if _, err := g.Detect(context.Background()); core.CodeOf(err) != core.CodeGitNotInstalled {
		t.Errorf("Detect without git: %v, want GIT_NOT_INSTALLED", err)
	}
}

func TestSetProgram(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	if _, err := g.Detect(ctx); err != nil {
		t.Fatal(err)
	}
	g.SetProgram(filepath.Join(t.TempDir(), "missing-git.exe"))
	if _, err := g.Detect(ctx); core.CodeOf(err) != core.CodeGitNotInstalled {
		t.Errorf("Detect with a missing program: %v, want GIT_NOT_INSTALLED", err)
	}
	g.SetProgram("")
	if _, err := g.Detect(ctx); err != nil {
		t.Errorf("Detect after reset: %v", err)
	}
}
