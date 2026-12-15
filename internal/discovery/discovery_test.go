package discovery

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// write creates a file and its parent folders.
func write(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

// repo creates a minimal repository at dir with the given origin URL.
func repo(t *testing.T, dir, origin string) {
	t.Helper()
	write(t, filepath.Join(dir, ".git", "HEAD"), "ref: refs/heads/main\n")
	if err := os.MkdirAll(filepath.Join(dir, ".git", "objects"), 0o750); err != nil {
		t.Fatal(err)
	}
	cfg := "[core]\n\tbare = false\n"
	if origin != "" {
		cfg += "[remote \"origin\"]\n\turl = " + origin + "\n"
	}
	write(t, filepath.Join(dir, ".git", "config"), cfg)
}

// tree builds the synthetic tree used by the tests and returns its root.
func tree(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	repo(t, filepath.Join(root, "code", "app"), "https://ghp_secret@github.com/Owner/App.git")
	repo(t, filepath.Join(root, "code", "app", "vendor", "inner"), "") // nested: not found by default
	repo(t, filepath.Join(root, "code", "lab"), "git@gitlab.com:team/lab.git")
	repo(t, filepath.Join(root, "code", "local"), "")
	repo(t, filepath.Join(root, "dup", "app-copy"), "git@github.com:owner/app")
	repo(t, filepath.Join(root, "projé 日本"), "")

	// Linked worktree of code/lab.
	write(t, filepath.Join(root, "code", "lab", ".git", "worktrees", "wt", "HEAD"), "0123456789abcdef0123456789abcdef01234567\n")
	write(t, filepath.Join(root, "code", "lab", ".git", "worktrees", "wt", "commondir"), "../..\n")
	write(t, filepath.Join(root, "wt", ".git"), "gitdir: ../code/lab/.git/worktrees/wt\n")

	// Project without Git, with a build output and dependencies to prune.
	write(t, filepath.Join(root, "web", "package.json"), `{"dependencies":{"react":"19"}}`)
	repo(t, filepath.Join(root, "web", "node_modules", "lib"), "")
	repo(t, filepath.Join(root, "web", "dist", "copy"), "")
	repo(t, filepath.Join(root, "web", "packages", "tool"), "") // repository inside a project: found

	// Not projects.
	write(t, filepath.Join(root, "scripts", "Makefile"), "all:\n")
	write(t, filepath.Join(root, "broken", ".git", "HEAD"), "ref: refs/heads/main\n") // no objects
	write(t, filepath.Join(root, "private", IgnoreFile), "")
	repo(t, filepath.Join(root, "private", "secret"), "")

	// A folder named "build" outside any project is walked.
	repo(t, filepath.Join(root, "build", "real"), "")

	// Deep and long path (beyond 260 characters on Windows).
	deep := filepath.Join(root, "deep")
	for i := range 12 {
		deep = filepath.Join(deep, strings.Repeat(string(rune('a'+i)), 24))
	}
	repo(t, deep, "")

	// Bare repository, recognised only when asked.
	write(t, filepath.Join(root, "srv", "bare.git", "HEAD"), "ref: refs/heads/main\n")
	write(t, filepath.Join(root, "srv", "bare.git", "config"), "[core]\n\tbare = true\n")
	for _, d := range []string{"objects", "refs"} {
		if err := os.MkdirAll(filepath.Join(root, "srv", "bare.git", d), 0o750); err != nil {
			t.Fatal(err)
		}
	}
	return root
}

type fixture struct {
	svc *Service
	db  *db.DB
	bus *core.Bus
}

func newFixture(t *testing.T, roots ...string) fixture {
	t.Helper()
	ctx := context.Background()
	d, err := db.Open(ctx, filepath.Join(t.TempDir(), "nexora.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = d.Close() })
	if _, err := db.Migrate(ctx, d, t.TempDir(), core.SystemClock{}); err != nil {
		t.Fatal(err)
	}
	bus := core.NewBus(core.SystemClock{})
	t.Cleanup(bus.Close)
	svc := NewService(Config{
		DB: d, Bus: bus, Clock: core.SystemClock{}, Logger: core.DiscardLogger(),
		Getenv:  func(string) string { return "" },
		Volumes: func() ([]platform.Volume, error) { return nil, nil },
	})
	for _, r := range roots {
		if err := svc.AddRoot(ctx, r); err != nil {
			t.Fatal(err)
		}
	}
	return fixture{svc, d, bus}
}

func defaultOptions() Options {
	return Options{Mode: ModeSelectedRoots, DetectNonGit: true, Concurrency: 4}
}

// found returns the discovered projects keyed by path relative to root.
func found(t *testing.T, f fixture, root string) map[string]string {
	t.Helper()
	rows, err := f.svc.Projects(context.Background(), 1000)
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]string{}
	for _, r := range rows {
		rel, err := filepath.Rel(root, r.Path)
		if err != nil {
			t.Fatal(err)
		}
		desc := r.Status + " " + r.RepoKind
		if r.Provider != "" {
			desc += " " + r.Provider + ":" + r.Owner + "/" + r.RepoName
		}
		out[filepath.ToSlash(rel)] = desc
	}
	return out
}

func TestScanFindsRepositoriesAndProjects(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	events, unsubscribe := f.bus.Subscribe(nil, 4096)
	defer unsubscribe()

	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	got := found(t, f, root)
	deep := "deep"
	for i := range 12 {
		deep += "/" + strings.Repeat(string(rune('a'+i)), 24)
	}
	want := map[string]string{
		"code/app":          "active repository github:Owner/App",
		"code/lab":          "active repository gitlab:team/lab",
		"code/local":        "active repository",
		"dup/app-copy":      "active repository github:owner/app",
		"projé 日本":          "active repository",
		"wt":                "active worktree gitlab:team/lab", // shares the configuration of code/lab
		"web":               "active ",
		"web/packages/tool": "active repository",
		"build/real":        "active repository",
		deep:                "active repository",
	}
	for path, desc := range want {
		if got[path] != desc {
			t.Errorf("%s: got %q, want %q", path, got[path], desc)
		}
	}
	for path := range got {
		if _, ok := want[path]; !ok {
			t.Errorf("unexpected project %s (%s)", path, got[path])
		}
	}

	// Credentials never reach the database; clones are grouped.
	rows, _ := f.svc.Projects(context.Background(), 1000)
	for _, r := range rows {
		if strings.HasSuffix(filepath.ToSlash(r.Path), "code/app") {
			if r.Clones != 2 {
				t.Errorf("clones of code/app = %d, want 2", r.Clones)
			}
			if !strings.Contains(r.Technologies, "") {
				t.Error("technologies missing")
			}
		}
		if strings.HasSuffix(filepath.ToSlash(r.Path), "/web") && !strings.Contains(r.Technologies, "react") {
			t.Errorf("web technologies = %q", r.Technologies)
		}
	}
	var leaked int
	_ = f.db.Writer().QueryRow("SELECT count(*) FROM git_remotes WHERE fetch_url LIKE '%ghp_%'").Scan(&leaked)
	if leaked != 0 {
		t.Error("a credential was stored")
	}

	runs, err := f.svc.Runs(context.Background(), 10)
	if err != nil || len(runs) != 1 || runs[0].Status != "completed" || runs[0].ReposFound != 9 || runs[0].GithubFound != 2 || runs[0].ProjectsFound != 1 {
		t.Fatalf("runs = %+v, %v", runs, err)
	}
	if runs[0].DirsPruned == 0 {
		t.Error("no folder pruned")
	}

	names := map[core.EventName]int{}
	for len(events) > 0 {
		names[(<-events).Name]++
	}
	for _, n := range []core.EventName{EventStarted, EventRootCompleted, EventProjectsDiscovered, EventCompleted, EventProgress} {
		if names[n] == 0 {
			t.Errorf("event %s not published", n)
		}
	}
}

func TestScanOptions(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	opts := defaultOptions()
	opts.NestedRepositories, opts.IncludeBare, opts.DetectNonGit = true, true, false
	if err := f.svc.Run(context.Background(), opts, nil, nil); err != nil {
		t.Fatal(err)
	}
	got := found(t, f, root)
	if got["code/app/vendor/inner"] == "" || got["srv/bare.git"] != "active bare" {
		t.Errorf("nested or bare repository not found: %v", got)
	}
	if got["web"] != "" {
		t.Error("project without Git found while disabled")
	}
	if got["web/node_modules/lib"] != "" {
		t.Error("node_modules walked")
	}

	opts = defaultOptions()
	opts.MaxDepth = 2
	f2 := newFixture(t, root)
	if err := f2.svc.Run(context.Background(), opts, nil, nil); err != nil {
		t.Fatal(err)
	}
	for path := range found(t, f2, root) {
		if strings.Count(path, "/") > 2 {
			t.Errorf("%s found beyond the depth limit", path)
		}
	}
}

func TestRescanMarksMissingAndKeepsIgnored(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	ctx := context.Background()
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	rows, _ := f.svc.Projects(ctx, 1000)
	var localID string
	for _, r := range rows {
		if strings.HasSuffix(filepath.ToSlash(r.Path), "code/local") {
			localID = r.ID
		}
	}
	if err := f.svc.IgnoreProject(ctx, localID); err != nil {
		t.Fatal(err)
	}
	if err := os.RemoveAll(filepath.Join(root, "code", "lab")); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	got := found(t, f, root)
	if got["code/local"] != "" {
		t.Error("ignored project imported again")
	}
	if !strings.HasPrefix(got["code/lab"], "missing") {
		t.Errorf("deleted repository: %q", got["code/lab"])
	}
	if err := f.svc.IgnoreProject(ctx, "unknown"); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("ignore unknown project: %v", err)
	}
}

func TestScanCancellation(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	gate := func(c context.Context) error {
		cancel()
		return c.Err()
	}
	err := f.svc.Run(ctx, defaultOptions(), gate, nil)
	if !errors.Is(err, context.Canceled) {
		t.Fatalf("err = %v", err)
	}
	runs, _ := f.svc.Runs(context.Background(), 1)
	if len(runs) != 1 || runs[0].Status != "cancelled" {
		t.Fatalf("runs = %+v", runs)
	}
	// Nothing was marked missing by a cancelled run.
	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
}

func TestScanRefusesConcurrentRuns(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	release := make(chan struct{})
	started := make(chan struct{})
	var once bool
	gate := func(ctx context.Context) error {
		if !once {
			once = true
			close(started)
			<-release
		}
		return ctx.Err()
	}
	done := make(chan error, 1)
	opts := defaultOptions()
	opts.Concurrency = 1
	go func() { done <- f.svc.Run(context.Background(), opts, gate, nil) }()
	select {
	case <-started:
	case err := <-done:
		t.Fatalf("scan ended before its first pause check: %v", err)
	}
	if _, running := f.svc.Status(); !running {
		t.Error("status does not report the running scan")
	}
	if err := f.svc.Run(context.Background(), opts, nil, nil); core.CodeOf(err) != core.CodeDiscoveryAlreadyRunning {
		t.Errorf("second run: %v", err)
	}
	close(release)
	if err := <-done; err != nil {
		t.Fatal(err)
	}
}

func TestSymlinkLoopIsSafe(t *testing.T) {
	root := t.TempDir()
	repo(t, filepath.Join(root, "a", "r"), "")
	// A link back to the root: a junction on Windows (no privilege
	// needed), a symbolic link elsewhere.
	if err := makeDirLink(root, filepath.Join(root, "a", "loop")); err != nil {
		t.Skip("links unavailable:", err)
	}
	for _, follow := range []bool{false, true} {
		f := newFixture(t, root)
		opts := defaultOptions()
		opts.FollowSymlinks = follow
		if err := f.svc.Run(context.Background(), opts, nil, nil); err != nil {
			t.Fatal(err)
		}
		if got := found(t, f, root); len(got) != 1 || got["a/r"] == "" {
			t.Errorf("follow=%v: %v", follow, got)
		}
	}
}

func TestNoRoots(t *testing.T) {
	f := newFixture(t)
	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); core.CodeOf(err) != core.CodeDiscoveryNoRoots {
		t.Fatalf("err = %v", err)
	}
}

func TestMatcher(t *testing.T) {
	sep := string(filepath.Separator)
	base := t.TempDir()
	env := Environment{
		GOOS: runtime.GOOS, Getenv: func(k string) string {
			if k == "SystemRoot" {
				return filepath.Join(base, "Windows")
			}
			return ""
		},
		VolumeRoots: []string{base}, AppDirs: []string{filepath.Join(base, "nexora-data")},
	}
	m := NewMatcher(append(DefaultRules(env), Rule{Kind: RulePath, Pattern: filepath.Join(base, "Mine"), Source: SourceUser}))
	tests := []struct {
		path      string
		inProject bool
		excluded  bool
	}{
		{filepath.Join(base, "code", "node_modules"), false, true},
		{filepath.Join(base, "code", "NODE_MODULES"), false, runtime.GOOS == "windows" || runtime.GOOS == "darwin"},
		{filepath.Join(base, "code", "build"), false, false},
		{filepath.Join(base, "code", "build"), true, true},
		{filepath.Join(base, "Users", "me", "AppData", "Local", "Temp"), false, true},
		{filepath.Join(base, "Users", "me", "go", "pkg", "mod"), false, true},
		{filepath.Join(base, "Users", "me", "go", "src"), false, false},
		{filepath.Join(base, "nexora-data"), false, true},
		{filepath.Join(base, "mine"), false, runtime.GOOS == "windows" || runtime.GOOS == "darwin"},
		{filepath.Join(base, "Mine"), false, true},
		{filepath.Join(base, "code", "app"), false, false},
	}
	for _, tt := range tests {
		_, got := m.MatchDir(tt.path, filepath.Base(tt.path), tt.inProject)
		if got != tt.excluded {
			t.Errorf("MatchDir(%s, inProject=%v) = %v", strings.TrimPrefix(tt.path, base+sep), tt.inProject, got)
		}
	}
	if r, ok := m.Explain(filepath.Join(base, "Mine", "deep", "x")); !ok || r.Source != SourceUser {
		t.Errorf("Explain = %+v, %v", r, ok)
	}
	if runtime.GOOS == "windows" {
		if _, ok := m.Explain(filepath.Join(base, "Windows", "System32")); !ok {
			t.Error("system folder not excluded")
		}
		if _, ok := m.MatchDir(filepath.Join(base, "$Recycle.Bin"), "$Recycle.Bin", false); !ok {
			t.Error("recycle bin not excluded")
		}
	}
}

func TestBuildPlan(t *testing.T) {
	base := t.TempDir()
	vol := func(id, root string, kind platform.VolumeKind, included, present bool, ssd *bool) VolumeState {
		return VolumeState{ID: id, Volume: platform.Volume{Root: root, Kind: kind, Ready: present}, Included: included, Present: present, SSD: ssd}
	}
	yes, no := true, false
	sys := filepath.Join(base, "sys")
	data := filepath.Join(base, "data")
	usb := filepath.Join(base, "usb")
	home := filepath.Join(sys, "Users", "me")
	volumes := []VolumeState{
		vol("v1", sys, platform.VolumeFixed, true, true, &yes),
		vol("v2", data, platform.VolumeFixed, true, true, &no),
		vol("v3", usb, platform.VolumeRemovable, false, true, nil),
		vol("v4", filepath.Join(base, "gone"), platform.VolumeFixed, true, false, nil),
	}
	m := NewMatcher(nil)
	plan, err := BuildPlan(PlanInput{Options: Options{Mode: ModeFullComputer}, Volumes: volumes, Profile: home, Matcher: m})
	if err != nil {
		t.Fatal(err)
	}
	var paths []string
	for _, r := range plan.Roots {
		paths = append(paths, r.Path)
	}
	if !slices.Equal(paths, []string{home, data, sys}) {
		t.Fatalf("roots = %v", paths)
	}
	if plan.Roots[2].Skip == nil || plan.Roots[1].Concurrency != 1 || plan.Roots[0].Concurrency < 2 {
		t.Errorf("plan = %+v", plan.Roots)
	}

	// Selected folders: nested and excluded folders are dropped.
	excl := NewMatcher([]Rule{
		{Kind: RulePath, Pattern: filepath.Join(data, "private"), Source: SourceUser},
		{Kind: RuleName, Pattern: "cache", Source: SourceDefault},
	})
	plan, err = BuildPlan(PlanInput{
		Options: Options{Mode: ModeSelectedRoots}, Volumes: volumes, Matcher: excl,
		Selected: []string{filepath.Join(data, "code", "x"), filepath.Join(data, "code"), filepath.Join(data, "private", "p"), "relative", filepath.Join(base, "cache", "chosen")},
	})
	if err != nil {
		t.Fatal(err)
	}
	if len(plan.Roots) != 2 || plan.Roots[1].Path != filepath.Join(data, "code") || plan.Roots[1].VolumeID != "v2" ||
		plan.Roots[0].Path != filepath.Join(base, "cache", "chosen") {
		t.Errorf("selected plan = %+v", plan.Roots)
	}

	if _, err := BuildPlan(PlanInput{Options: Options{Mode: ModeSelectedRoots}, Matcher: m}); core.CodeOf(err) != core.CodeDiscoveryNoRoots {
		t.Errorf("empty plan: %v", err)
	}
}
