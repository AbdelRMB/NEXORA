package fstree

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestRepositories(t *testing.T) {
	tr := New(t)
	tr.Repo("a", RepoOptions{Origin: "https://github.com/o/a.git", Remotes: map[string]string{"up": "git@github.com:u/a"}}).
		Repo("b", RepoOptions{Detached: "0123456789abcdef0123456789abcdef01234567"}).
		Bare("srv/c.git").
		Worktree("wt", "a", "feature").
		Submodule("a", "libs/x", RepoOptions{Origin: "https://github.com/o/x.git"})

	read := func(rel string) string {
		t.Helper()
		b, err := os.ReadFile(tr.Path(rel))
		if err != nil {
			t.Fatal(err)
		}
		return string(b)
	}
	if cfg := read("a/.git/config"); !strings.Contains(cfg, "https://github.com/o/a.git") || !strings.Contains(cfg, `[remote "up"]`) {
		t.Errorf("config = %q", cfg)
	}
	if head := read("b/.git/HEAD"); !strings.HasPrefix(head, "0123") {
		t.Errorf("HEAD = %q", head)
	}
	if cfg := read("srv/c.git/config"); !strings.Contains(cfg, "bare = true") {
		t.Errorf("bare config = %q", cfg)
	}
	if g := read("wt/.git"); !strings.Contains(g, filepath.Join("a", ".git", "worktrees", "feature")) {
		t.Errorf("worktree .git = %q", g)
	}
	if g := read("a/libs/x/.git"); !strings.Contains(g, filepath.Join(".git", "modules", "libs", "x")) {
		t.Errorf("submodule .git = %q", g)
	}
	if m := read("a/.gitmodules"); !strings.Contains(m, "path = libs/x") {
		t.Errorf(".gitmodules = %q", m)
	}
}

func TestLinksAndLoops(t *testing.T) {
	tr := New(t)
	tr.File("target/inside.txt", "x")
	if !tr.Link("links/to-target", "target") {
		t.Skip("links unavailable")
	}
	if _, err := os.Stat(tr.Path("links/to-target/inside.txt")); err != nil {
		t.Fatal(err)
	}
	info, err := os.Lstat(tr.Path("links/to-target"))
	if err != nil || info.Mode()&os.ModeSymlink == 0 && info.Mode()&os.ModeIrregular == 0 {
		t.Errorf("link mode = %v, %v", info.Mode(), err)
	}
	if !tr.Loop("a/b/up", "a") {
		t.Fatal("loop refused")
	}
	if _, err := os.Stat(tr.Path("a/b/up/b/up/b")); err != nil {
		t.Errorf("loop not followed: %v", err)
	}
}

func TestDenied(t *testing.T) {
	tr := New(t)
	tr.File("secret/file.txt", "x")
	if !tr.Denied("secret") {
		t.Skip("cannot deny access here")
	}
	if _, err := os.ReadDir(tr.Path("secret")); err == nil {
		t.Fatal("folder still readable")
	}
}

func TestDeepAndGenerate(t *testing.T) {
	tr := New(t)
	deep := tr.Deep("deep", 12, 24)
	if len(tr.Path(deep)) <= 260 {
		t.Errorf("path of %d characters", len(tr.Path(deep)))
	}
	if _, err := os.Stat(tr.Path(deep)); err != nil {
		t.Fatal(err)
	}

	spec := Spec{Depth: 3, Width: 3, Files: 1, RepoRatio: 0.3, NodeRatio: 0.2, Seed: 7}
	a, b := tr.Generate("gen-a", spec), New(t).Generate("gen-b", spec)
	if a.Dirs != 1+3+9+27 || a.Files != a.Dirs || a.Repos == 0 || a.NodeProjects == 0 {
		t.Errorf("stats = %+v", a)
	}
	if a.Repos != b.Repos || a.NodeProjects != b.NodeProjects {
		t.Errorf("same seed, different trees: %+v / %+v", a, b)
	}
	for _, rel := range a.ReposRel {
		if _, err := os.Stat(tr.Path(rel + "/.git/HEAD")); err != nil {
			t.Error(err)
		}
	}
}
