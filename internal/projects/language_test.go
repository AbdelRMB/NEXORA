package projects

import (
	"fmt"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/testutil/fstree"
)

func TestSampleLanguage(t *testing.T) {
	tr := fstree.New(t)
	for i := range 30 {
		tr.File(fmt.Sprintf("internal/pkg%d/file.go", i), "package x")
	}
	for i := range 12 {
		tr.File(fmt.Sprintf("scripts/s%d.py", i), "")
	}
	for i := range 200 {
		tr.File(fmt.Sprintf("node_modules/lib/f%d.js", i), "") // dependencies
		tr.File(fmt.Sprintf("generated/api/f%d.ts", i), "")    // ignored by .gitignore
		tr.File(fmt.Sprintf(".cache/f%d.ts", i), "")           // hidden folder
	}
	tr.File(".gitignore", "# generated code\n/generated/\n*.tmp\n!keep.tmp\n")
	tr.File("go.mod", "module x")

	got := SampleLanguage(tr.Root, []string{"go"}, SampleLimits{})
	if got.Language != "go" || got.Counts["go"] != 30 || got.Counts["python"] != 12 || got.Counts["typescript"] != 0 || got.Counts["javascript"] != 0 {
		t.Errorf("sample = %+v", got)
	}

	// Markers weigh: 12 Python files and a few more Go ones, with a Python
	// marker, make a Python project.
	py := fstree.New(t)
	for i := range 15 {
		py.File(fmt.Sprintf("app/m%d.py", i), "")
	}
	for i := range 18 {
		py.File(fmt.Sprintf("tools/t%d.go", i), "")
	}
	if got := SampleLanguage(py.Root, []string{"python"}, SampleLimits{}); got.Language != "python" {
		t.Errorf("weighted language = %q (%v)", got.Language, got.Counts)
	}

	// Bounds.
	big := fstree.New(t)
	for i := range 50 {
		big.File(fmt.Sprintf("a/f%d.rs", i), "")
	}
	big.File(big.Deep("deep", 8, 3)+"/x.go", "")
	if got := SampleLanguage(big.Root, nil, SampleLimits{MaxFiles: 20, MaxDepth: 6}); got.Files != 20 || got.Counts["go"] != 0 {
		t.Errorf("bounded sample = %+v", got)
	}
	if got := SampleLanguage(fstree.New(t).Root, nil, SampleLimits{}); got.Language != "" {
		t.Errorf("empty folder language = %q", got.Language)
	}
}
