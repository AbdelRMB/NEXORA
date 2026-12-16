package git

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"strconv"
	"strings"
)

// Head is the current position of a repository.
type Head struct {
	Branch   string // short branch name; empty when detached
	Commit   string // commit ID; empty when the repository has no commit yet
	Detached bool   // HEAD points to a commit, not to a branch
	Unborn   bool   // no commit yet (new repository, or orphan branch)
}

// EntryKind is the kind of a status entry.
type EntryKind string

// Entry kinds of "git status --porcelain=v2".
const (
	EntryChanged   EntryKind = "changed"   // "1": modified, added, deleted, type changed
	EntryRenamed   EntryKind = "renamed"   // "2" with R
	EntryCopied    EntryKind = "copied"    // "2" with C
	EntryUnmerged  EntryKind = "unmerged"  // "u": conflict
	EntryUntracked EntryKind = "untracked" // "?"
	EntryIgnored   EntryKind = "ignored"   // "!"
)

// Submodule is the state of an entry that is a submodule.
type Submodule struct {
	IsSubmodule   bool
	CommitChanged bool // the recorded commit differs
	Modified      bool // tracked changes inside the submodule
	Untracked     bool // untracked files inside the submodule
}

// Unchanged is the state letter of an unchanged side of an entry.
const Unchanged = '.'

// Entry is one changed path.
type Entry struct {
	Kind     EntryKind
	Path     string
	OrigPath string // source of a rename or a copy
	// Index (X) and Worktree (Y) are the porcelain letters: M modified,
	// T type changed, A added, D deleted, R renamed, C copied, U unmerged,
	// '.' unchanged. Index is the staged side, Worktree the unstaged side.
	Index, Worktree byte
	Score           int // similarity of a rename or copy, in percent
	Submodule       Submodule
}

// Staged reports whether the entry has staged changes.
func (e Entry) Staged() bool {
	return (e.Kind == EntryChanged || e.Kind == EntryRenamed || e.Kind == EntryCopied) && e.Index != Unchanged
}

// Unstaged reports whether the entry has changes in the working tree that
// are not staged.
func (e Entry) Unstaged() bool {
	return (e.Kind == EntryChanged || e.Kind == EntryRenamed || e.Kind == EntryCopied) && e.Worktree != Unchanged
}

// Status is the parsed output of "git status --porcelain=v2 --branch -z".
type Status struct {
	Head Head
	// Upstream is the tracked branch ("origin/main"); empty when none.
	Upstream string
	// HasAheadBehind is false when there is no upstream, or when it is gone.
	HasAheadBehind bool
	Ahead, Behind  int
	Entries        []Entry
}

// Counts summarises a status.
type Counts struct {
	Staged    int // entries with staged changes
	Unstaged  int // entries with unstaged changes
	Untracked int
	Conflicts int
	Ignored   int
}

// Counts returns the number of entries in each state. An entry can be both
// staged and unstaged.
func (s Status) Counts() Counts {
	var c Counts
	for _, e := range s.Entries {
		switch e.Kind {
		case EntryUntracked:
			c.Untracked++
		case EntryIgnored:
			c.Ignored++
		case EntryUnmerged:
			c.Conflicts++
		default:
			if e.Staged() {
				c.Staged++
			}
			if e.Unstaged() {
				c.Unstaged++
			}
		}
	}
	return c
}

// Clean reports whether nothing is staged, modified, untracked or in
// conflict.
func (s Status) Clean() bool {
	c := s.Counts()
	return c.Staged == 0 && c.Unstaged == 0 && c.Untracked == 0 && c.Conflicts == 0
}

// ErrMalformedStatus is returned for output that does not follow porcelain v2.
var ErrMalformedStatus = errors.New("malformed git status output")

func malformed(format string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrMalformedStatus, fmt.Sprintf(format, args...))
}

// ParseStatus parses the output of
// "git status --porcelain=v2 --branch -z": NUL-terminated records, headers
// first. Paths are taken as they are (no quoting with -z).
func ParseStatus(data []byte) (Status, error) {
	var s Status
	records := bytes.Split(data, []byte{0})
	for i := 0; i < len(records); i++ {
		rec := string(records[i])
		if rec == "" {
			continue // trailing terminator
		}
		var err error
		switch rec[0] {
		case '#':
			err = s.parseHeader(rec)
		case '1':
			err = s.parseChanged(rec)
		case '2':
			if i+1 >= len(records) {
				return Status{}, malformed("rename without its original path")
			}
			i++
			err = s.parseRenamed(rec, string(records[i]))
		case 'u':
			err = s.parseUnmerged(rec)
		case '?':
			err = s.parseSimple(rec, EntryUntracked)
		case '!':
			err = s.parseSimple(rec, EntryIgnored)
		default:
			err = malformed("unknown record %q", rec[:1])
		}
		if err != nil {
			return Status{}, err
		}
	}
	return s, nil
}

func (s *Status) parseHeader(rec string) error {
	name, value, _ := strings.Cut(strings.TrimPrefix(rec, "# "), " ")
	switch name {
	case "branch.oid":
		if value == "(initial)" {
			s.Head.Unborn = true
		} else {
			s.Head.Commit = value
		}
	case "branch.head":
		if value == "(detached)" {
			s.Head.Detached = true
		} else {
			s.Head.Branch = value
		}
	case "branch.upstream":
		s.Upstream = value
	case "branch.ab":
		ahead, behind, ok := strings.Cut(value, " ")
		a, errA := strconv.Atoi(strings.TrimPrefix(ahead, "+"))
		b, errB := strconv.Atoi(strings.TrimPrefix(behind, "-"))
		if !ok || errA != nil || errB != nil || a < 0 || b < 0 {
			return malformed("branch.ab %q", value)
		}
		s.HasAheadBehind, s.Ahead, s.Behind = true, a, b
	}
	// Other headers (stash…) are ignored.
	return nil
}

// fields splits rec into n space-separated fields; the last one (a path)
// may contain spaces.
func fields(rec string, n int) ([]string, error) {
	parts := strings.SplitN(rec, " ", n)
	if len(parts) != n || parts[n-1] == "" {
		return nil, malformed("record %q has %d fields, want %d", rec[:1], len(parts), n)
	}
	return parts, nil
}

func parseXY(xy string) (byte, byte, error) {
	if len(xy) != 2 {
		return 0, 0, malformed("state %q", xy)
	}
	return xy[0], xy[1], nil
}

func parseSubmodule(sub string) (Submodule, error) {
	switch {
	case sub == "N...":
		return Submodule{}, nil
	case len(sub) == 4 && sub[0] == 'S':
		return Submodule{
			IsSubmodule:   true,
			CommitChanged: sub[1] == 'C',
			Modified:      sub[2] == 'M',
			Untracked:     sub[3] == 'U',
		}, nil
	}
	return Submodule{}, malformed("submodule state %q", sub)
}

func (s *Status) parseChanged(rec string) error {
	f, err := fields(rec, 9) // 1 XY sub mH mI mW hH hI path
	if err != nil {
		return err
	}
	return s.add(Entry{Kind: EntryChanged, Path: f[8]}, f[1], f[2])
}

func (s *Status) parseRenamed(rec, orig string) error {
	f, err := fields(rec, 10) // 2 XY sub mH mI mW hH hI Xscore path
	if err != nil {
		return err
	}
	if orig == "" || len(f[8]) < 2 {
		return malformed("rename %q", f[8])
	}
	kind := EntryRenamed
	if f[8][0] == 'C' {
		kind = EntryCopied
	}
	score, err := strconv.Atoi(f[8][1:])
	if err != nil {
		return malformed("rename score %q", f[8])
	}
	return s.add(Entry{Kind: kind, Path: f[9], OrigPath: orig, Score: score}, f[1], f[2])
}

func (s *Status) parseUnmerged(rec string) error {
	f, err := fields(rec, 11) // u XY sub m1 m2 m3 mW h1 h2 h3 path
	if err != nil {
		return err
	}
	return s.add(Entry{Kind: EntryUnmerged, Path: f[10]}, f[1], f[2])
}

func (s *Status) add(e Entry, xy, sub string) error {
	var err error
	if e.Index, e.Worktree, err = parseXY(xy); err != nil {
		return err
	}
	if e.Submodule, err = parseSubmodule(sub); err != nil {
		return err
	}
	s.Entries = append(s.Entries, e)
	return nil
}

func (s *Status) parseSimple(rec string, kind EntryKind) error {
	path, ok := strings.CutPrefix(rec[1:], " ")
	if !ok || path == "" {
		return malformed("record %q without path", rec[:1])
	}
	s.Entries = append(s.Entries, Entry{Kind: kind, Path: path, Index: Unchanged, Worktree: Unchanged})
	return nil
}

// statusArgs is the status command of GIT-010. Submodules only report
// changed commits, not their own dirty files: it keeps the command fast.
var statusArgs = []string{
	"status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--ignore-submodules=dirty",
}

// Status reads the state of the repository at dir: branch, upstream,
// ahead and behind counts, and changed paths.
func (g *Git) Status(ctx context.Context, dir string) (Status, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: statusArgs})
	if err != nil {
		return Status{}, err
	}
	return ParseStatus([]byte(res.Stdout))
}
