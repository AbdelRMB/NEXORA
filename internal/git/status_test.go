package git

import (
	"encoding/json"
	"errors"
	"flag"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

var update = flag.Bool("update", false, "rewrite the golden files of testdata/status")

// entryJSON makes the state letters readable in golden files.
type entryJSON struct {
	Kind      EntryKind  `json:"kind"`
	Path      string     `json:"path"`
	OrigPath  string     `json:"origPath,omitempty"`
	XY        string     `json:"xy"`
	Score     int        `json:"score,omitempty"`
	Submodule *Submodule `json:"submodule,omitempty"`
	Staged    bool       `json:"staged"`
	Unstaged  bool       `json:"unstaged"`
}

type statusJSON struct {
	Head           Head        `json:"head"`
	Upstream       string      `json:"upstream,omitempty"`
	HasAheadBehind bool        `json:"hasAheadBehind"`
	Ahead          int         `json:"ahead"`
	Behind         int         `json:"behind"`
	Entries        []entryJSON `json:"entries"`
	Counts         Counts      `json:"counts"`
	Clean          bool        `json:"clean"`
}

func toJSON(t *testing.T, s Status) []byte {
	t.Helper()
	out := statusJSON{
		Head: s.Head, Upstream: s.Upstream, HasAheadBehind: s.HasAheadBehind, Ahead: s.Ahead, Behind: s.Behind,
		Entries: []entryJSON{}, Counts: s.Counts(), Clean: s.Clean(),
	}
	for _, e := range s.Entries {
		j := entryJSON{
			Kind: e.Kind, Path: e.Path, OrigPath: e.OrigPath, XY: string([]byte{e.Index, e.Worktree}),
			Score: e.Score, Staged: e.Staged(), Unstaged: e.Unstaged(),
		}
		if e.Submodule.IsSubmodule {
			j.Submodule = &e.Submodule
		}
		out.Entries = append(out.Entries, j)
	}
	data, err := json.MarshalIndent(out, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	return append(data, '\n')
}

// TestParseStatusGolden parses outputs recorded from real repositories
// (testdata/status/*.z). Run with -update to rewrite the expected JSON.
func TestParseStatusGolden(t *testing.T) {
	inputs, err := filepath.Glob(filepath.Join("testdata", "status", "*.z"))
	if err != nil || len(inputs) == 0 {
		t.Fatalf("no recorded status: %v", err)
	}
	for _, input := range inputs {
		name := strings.TrimSuffix(filepath.Base(input), ".z")
		t.Run(name, func(t *testing.T) {
			data, err := os.ReadFile(input)
			if err != nil {
				t.Fatal(err)
			}
			status, err := ParseStatus(data)
			if err != nil {
				t.Fatal(err)
			}
			got := toJSON(t, status)
			golden := strings.TrimSuffix(input, ".z") + ".json"
			if *update {
				if err := os.WriteFile(golden, got, 0o600); err != nil {
					t.Fatal(err)
				}
			}
			want, err := os.ReadFile(golden)
			if err != nil {
				t.Fatal(err)
			}
			if string(got) != strings.ReplaceAll(string(want), "\r\n", "\n") {
				t.Errorf("%s differs from %s:\n%s", input, golden, got)
			}
		})
	}
}

func TestParseStatusCases(t *testing.T) {
	data := "# branch.oid 1234567890123456789012345678901234567890\x00# branch.head feat/x\x00" +
		"# stash 2\x00" +
		"! build/out.bin\x00" +
		"2 .C N... 100644 100644 100644 aaaa bbbb C75 copy.txt\x00orig.txt\x00" +
		"1 T. N... 120000 100644 100644 aaaa bbbb link\x00"
	s, err := ParseStatus([]byte(data))
	if err != nil {
		t.Fatal(err)
	}
	if s.Head.Branch != "feat/x" || s.Head.Detached || s.Head.Unborn || s.HasAheadBehind {
		t.Errorf("head = %+v, hasAheadBehind = %v", s.Head, s.HasAheadBehind)
	}
	if len(s.Entries) != 3 {
		t.Fatalf("entries = %+v", s.Entries)
	}
	if e := s.Entries[0]; e.Kind != EntryIgnored || e.Path != "build/out.bin" {
		t.Errorf("ignored = %+v", e)
	}
	if e := s.Entries[1]; e.Kind != EntryCopied || e.OrigPath != "orig.txt" || e.Score != 75 || e.Staged() || !e.Unstaged() {
		t.Errorf("copy = %+v", e)
	}
	c := s.Counts()
	if c.Ignored != 1 || c.Staged != 1 || c.Unstaged != 1 || !s.Clean() == (c.Staged == 0) {
		t.Errorf("counts = %+v", c)
	}
}

func TestParseStatusMalformed(t *testing.T) {
	for _, data := range []string{
		"x unknown\x00",
		"1 M N... 100644 100644 100644 a b path\x00", // XY of one letter
		"1 .M N... 100644\x00",
		"2 R. N... 100644 100644 100644 a b R100 new\x00", // original path missing
		"2 R. N... 100644 100644 100644 a b Rxx new\x00old\x00",
		"u UU Q... 1 2 3 4 a b c path\x00",
		"? \x00",
		"# branch.ab +x -1\x00",
	} {
		if _, err := ParseStatus([]byte(data)); !errors.Is(err, ErrMalformedStatus) {
			t.Errorf("ParseStatus(%q) error = %v, want ErrMalformedStatus", data, err)
		}
	}
}

func FuzzParseStatus(f *testing.F) {
	inputs, _ := filepath.Glob(filepath.Join("testdata", "status", "*.z"))
	for _, input := range inputs {
		if data, err := os.ReadFile(input); err == nil {
			f.Add(data)
		}
	}
	f.Add([]byte("2 R. N... 1 2 3 a b R1 x\x00"))
	f.Fuzz(func(t *testing.T, data []byte) {
		s, err := ParseStatus(data)
		if err != nil {
			return
		}
		c := s.Counts()
		if c.Staged < 0 || c.Unstaged < 0 || c.Staged > len(s.Entries) || s.Ahead < 0 || s.Behind < 0 {
			t.Fatalf("inconsistent status %+v", s)
		}
	})
}
