package fstree

import (
	"fmt"
	"math/rand/v2"
)

// Spec describes a generated tree.
type Spec struct {
	Depth     int     // levels of folders below the root
	Width     int     // sub-folders per folder
	Files     int     // files per folder
	RepoRatio float64 // probability that a leaf folder is a repository
	NodeRatio float64 // probability that a leaf folder is a node project with node_modules
	Seed      uint64  // same seed, same tree
}

// Stats counts what Generate created.
type Stats struct {
	Dirs, Files, Repos, NodeProjects int
	ReposRel                         []string
}

// Generate fills rel with a tree following spec. Repositories have an
// origin on github.com named after their path.
func (t *Tree) Generate(rel string, spec Spec) Stats {
	t.tb.Helper()
	rng := rand.New(rand.NewPCG(spec.Seed, spec.Seed^0x9e3779b97f4a7c15)) //nolint:gosec // reproducible test data
	var st Stats
	var walk func(path string, level int)
	walk = func(path string, level int) {
		t.Dir(path)
		st.Dirs++
		for i := range spec.Files {
			t.File(fmt.Sprintf("%s/file-%d.txt", path, i), "x")
			st.Files++
		}
		if level == spec.Depth {
			switch r := rng.Float64(); {
			case r < spec.RepoRatio:
				t.Repo(path, RepoOptions{Origin: fmt.Sprintf("https://github.com/test/repo-%d.git", st.Repos)})
				st.Repos++
				st.ReposRel = append(st.ReposRel, path)
			case r < spec.RepoRatio+spec.NodeRatio:
				t.NodePackage(path, 3)
				st.NodeProjects++
			}
			return
		}
		for i := range spec.Width {
			walk(fmt.Sprintf("%s/d%d", path, i), level+1)
		}
	}
	walk(rel, 0)
	return st
}
