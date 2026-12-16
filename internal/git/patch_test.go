package git

import (
	"testing"
)

func TestParsePatch(t *testing.T) {
	patch := "diff --git a/dir/a b.txt b/dir/a b.txt\n" +
		"index 1..2 100644\n--- a/dir/a b.txt\n+++ b/dir/a b.txt\n" +
		"@@ -1,3 +1,3 @@ func main\n one\n-two\n+deux\n three\n\\ No newline at end of file\n" +
		"diff --git a/old.go b/new.go\nsimilarity index 90%\nrename from old.go\nrename to new.go\n" +
		"diff --git \"a/t\\303\\251st\\tx\" \"b/t\\303\\251st\\tx\"\nnew file mode 100755\n--- /dev/null\n+++ \"b/t\\303\\251st\\tx\"\n@@ -0,0 +1 @@\n+--- not a header\n" +
		"diff --git a/img.png b/img.png\nindex 1..2 100644\nBinary files a/img.png and b/img.png differ\n" +
		"diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n"
	files, err := ParsePatch(patch)
	if err != nil {
		t.Fatal(err)
	}
	if len(files) != 5 {
		t.Fatalf("%d files: %+v", len(files), files)
	}
	a := files[0]
	if a.Path != "dir/a b.txt" || a.Additions != 1 || a.Deletions != 1 || len(a.Hunks[0].Lines) != 4 {
		t.Errorf("a = %+v", a)
	}
	l := a.Hunks[0].Lines
	if l[0].Old != 1 || l[0].New != 1 || l[1].Old != 2 || l[2].New != 2 || l[3].Old != 3 || l[3].New != 3 || !l[3].NoNewline {
		t.Errorf("line numbers = %+v", l)
	}
	if r := files[1]; r.Status != FileRenamed || r.OldPath != "old.go" || r.Path != "new.go" || r.Similarity != 90 {
		t.Errorf("rename = %+v", r)
	}
	if n := files[2]; n.Status != FileAdded || n.Path != "tést\tx" || n.NewMode != "100755" || n.Hunks[0].Lines[0].Text != "--- not a header" {
		t.Errorf("new = %+v", n)
	}
	if !files[3].Binary || files[3].Path != "img.png" {
		t.Errorf("binary = %+v", files[3])
	}
	if m := files[4]; m.OldMode != "100644" || m.NewMode != "100755" || m.Path != "run.sh" {
		t.Errorf("mode = %+v", m)
	}
}

func FuzzParsePatch(f *testing.F) {
	f.Add("diff --git a/x b/x\n@@ -1 +1 @@\n-a\n+b\n")
	f.Add("diff --git \"a/\\377\" b/y\n@@ -")
	f.Fuzz(func(t *testing.T, s string) {
		_, _ = ParsePatch(s)
	})
}

func TestParseLogAndBranches(t *testing.T) {
	out := "abc\x1fp1 p2\x1fAnn\x1fann@x\x1f1700000000\x1fHEAD -> main, tag: v1\x1fMerge it\x00\n" +
		"def\x1f\x1fBob\x1fb@x\x1f1600000000\x1f\x1fFirst\x00"
	commits, err := parseLog(out)
	if err != nil || len(commits) != 2 || len(commits[0].Parents) != 2 || commits[0].Refs[1] != "tag: v1" || len(commits[1].Parents) != 0 {
		t.Fatalf("commits = %+v, %v", commits, err)
	}
	if _, err := parseLog("broken\x00"); err == nil {
		t.Error("malformed record accepted")
	}
	branches := parseBranches("refs/heads/main\x1fa\x1forigin/main\x1fahead 2, behind 1\x1f1700000000\x1fAnn\x1f*\x1fsubject\n" +
		"refs/remotes/origin/HEAD\x1fa\x1f\x1f\x1f1\x1f\x1f \x1fs\n" +
		"refs/heads/old\x1fb\x1forigin/old\x1fgone\x1f1\x1fAnn\x1f \x1fs\n")
	if len(branches) != 2 || branches[0].Ahead != 2 || branches[0].Behind != 1 || !branches[0].Current || !branches[1].UpstreamGone {
		t.Fatalf("branches = %+v", branches)
	}
	remotes := parseRemotes("origin\thttps://me:tok@github.com/a/b (fetch)\norigin\thttps://me:tok@github.com/a/b (push)\nup\tgit@x:y (fetch)\nup\tgit@x:z (push)\n")
	if len(remotes) != 2 || remotes[0].FetchURL != "https://***@github.com/a/b" || remotes[0].PushURL != "" || remotes[1].PushURL != "git@x:z" {
		t.Fatalf("remotes = %+v", remotes)
	}
}
