package git

import (
	"context"
	"fmt"
	"strconv"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

// Risk R-05: cost of reading the status of many repositories. Each
// repository has 200 tracked files, 3 modified and 2 untracked.
func BenchmarkRefreshAll(b *testing.B) {
	if !gitrepo.Available() {
		b.Skip("git is not installed")
	}
	for k, v := range gitrepo.Env() {
		b.Setenv(k, v)
	}
	const repos = 100
	d := testdb.Open(b)
	for i := range repos {
		r := gitrepo.New(b)
		files := map[string]string{}
		for f := range 200 {
			files[fmt.Sprintf("src/pkg%d/file%d.go", f%10, f)] = "package x // " + strconv.Itoa(f)
		}
		r.Commit("init", files)
		r.Write("src/pkg0/file0.go", "changed").Write("src/pkg1/file1.go", "changed").Write("src/pkg2/file2.go", "changed")
		r.Write("new1.txt", "n").Write("new2.txt", "n")
		testdb.InsertProject(b, d, testdb.Project{ID: strconv.Itoa(i), Path: r.Dir, Repo: &testdb.Repository{}})
	}
	runner := process.NewRunner(nil)
	runner.SetLimit(ProcessCategory, DefaultRefreshConcurrency)
	g := New(runner, nil)
	bus := core.NewBus(core.SystemClock{})
	b.Cleanup(bus.Close)
	s := NewStatuses(g, d, bus, core.SystemClock{}, nil)
	b.ReportMetric(repos, "repos")
	for b.Loop() {
		if err := s.RefreshAll(context.Background(), DefaultRefreshConcurrency, nil); err != nil {
			b.Fatal(err)
		}
	}
}
