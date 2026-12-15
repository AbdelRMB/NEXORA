package pathguard

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func TestCleanWindowsRules(t *testing.T) {
	rejected := []string{
		"", "relative\\path", "C:relative", `\\.\PhysicalDrive0`, `\\?\C:\x`, `C:\dir\CON`, `C:\dir\nul.txt`,
		`C:\dir\COM1`, `C:\dir\file.txt:stream`, `C:\dir\file.txt::$DATA`, `C:\dir\a*b`, `C:\dir\trailing.`,
		`C:\dir\trailing `, "C:\\dir\x00x",
	}
	for _, p := range rejected {
		if _, err := clean(p, true); err == nil {
			t.Errorf("clean(%q) accepted", p)
		}
	}
	if runtime.GOOS != "windows" {
		return
	}
	accepted := map[string]string{
		`C:\Users\dev\project`:  `C:\Users\dev\project`,
		`C:/Users/dev/../dev/x`: `C:\Users\dev\x`,
		`\\server\share\repo`:   `\\server\share\repo`,
		`C:\dir\console.log`:    `C:\dir\console.log`,
		`C:\dir\.git\config`:    `C:\dir\.git\config`,
	}
	for in, want := range accepted {
		got, err := Clean(in)
		if err != nil || got != want {
			t.Errorf("Clean(%q) = %q, %v; want %q", in, got, err, want)
		}
	}
}

func TestKeyAndWithin(t *testing.T) {
	if key(`C:/Users/Dev/`, "windows") != `c:\users\dev` {
		t.Fatal("windows key")
	}
	if key("/home/Dev/", "linux") != "/home/Dev" || key("/", "linux") != "/" {
		t.Fatal("linux key")
	}
	sep := `\`
	cases := []struct {
		root, path string
		want       bool
	}{
		{`c:\a`, `c:\a`, true},
		{`c:\a`, `c:\a\b`, true},
		{`c:\a`, `c:\ab`, false},
		{`c:`, `c:\x`, true},
		{`c:\a\b`, `c:\a`, false},
	}
	for _, c := range cases {
		if got := within(c.root, c.path, sep); got != c.want {
			t.Errorf("within(%q, %q) = %v", c.root, c.path, got)
		}
	}
}

func setup(t *testing.T) (root, outside string, g *Guard) {
	t.Helper()
	base := t.TempDir()
	root = filepath.Join(base, "root")
	outside = filepath.Join(base, "outside")
	for _, d := range []string{filepath.Join(root, "sub"), outside} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.WriteFile(filepath.Join(outside, "secret.txt"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	g, err := New(root)
	if err != nil {
		t.Fatal(err)
	}
	return root, outside, g
}

func TestGuardRejectsTraversal(t *testing.T) {
	root, outside, g := setup(t)
	if _, err := g.Resolve(filepath.Join(root, "sub")); err != nil {
		t.Fatalf("inside path rejected: %v", err)
	}
	if _, err := g.Resolve(filepath.Join(root, "..", "outside", "secret.txt")); core.CodeOf(err) != core.CodePathOutsideRoot {
		t.Fatalf("traversal: %v", err)
	}
	if _, err := g.Join(root, "../outside/secret.txt"); core.CodeOf(err) != core.CodePathOutsideRoot {
		t.Fatalf("relative traversal: %v", err)
	}
	if _, err := g.Join(root, outside); err == nil {
		t.Fatal("absolute path accepted by Join")
	}
	if _, err := g.Resolve(filepath.Join(root, "missing")); core.CodeOf(err) != core.CodePathNotFound {
		t.Fatalf("missing: %v", err)
	}
	if got, err := g.ResolveNew(filepath.Join(root, "sub", "new.txt")); err != nil || !strings.HasSuffix(got, "new.txt") {
		t.Fatalf("ResolveNew: %q %v", got, err)
	}
	if _, err := g.ResolveNew(filepath.Join(outside, "new.txt")); core.CodeOf(err) != core.CodePathOutsideRoot {
		t.Fatalf("ResolveNew outside: %v", err)
	}
}

func TestGuardRejectsLinkEscape(t *testing.T) {
	root, outside, g := setup(t)
	link := filepath.Join(root, "escape")
	if err := os.Symlink(outside, link); err != nil {
		t.Skipf("symlinks unavailable: %v", err)
	}
	if _, err := g.Resolve(filepath.Join(link, "secret.txt")); core.CodeOf(err) != core.CodePathOutsideRoot {
		t.Fatalf("link escape: %v", err)
	}
	if _, err := g.Join(root, "escape/secret.txt"); core.CodeOf(err) != core.CodePathOutsideRoot {
		t.Fatalf("link escape through Join: %v", err)
	}
}

func FuzzPathGuard(f *testing.F) {
	for _, seed := range []string{"sub", "../outside", "sub/../../outside", "CON", "a:b", "..\\..", "sub/./x", "\x00"} {
		f.Add(seed)
	}
	base := f.TempDir()
	root := filepath.Join(base, "root")
	if err := os.MkdirAll(filepath.Join(root, "sub"), 0o700); err != nil {
		f.Fatal(err)
	}
	g, err := New(root)
	if err != nil {
		f.Fatal(err)
	}
	resolvedRoot := g.roots[0]
	f.Fuzz(func(t *testing.T, rel string) {
		for _, candidate := range []string{filepath.Join(root, rel), rel} {
			got, err := g.Resolve(candidate)
			if err == nil && !Within(resolvedRoot, got) {
				t.Fatalf("Resolve(%q) escaped the root: %q", candidate, got)
			}
		}
		if got, err := g.Join(root, rel); err == nil && !Within(resolvedRoot, got) {
			t.Fatalf("Join(%q) escaped the root: %q", rel, got)
		}
	})
}
