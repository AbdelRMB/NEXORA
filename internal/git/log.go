package git

import (
	"context"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Commit is a commit of the history.
type Commit struct {
	Hash        string
	Parents     []string
	AuthorName  string
	AuthorEmail string
	AuthorTime  time.Time
	Subject     string
	// Refs are the branches and tags pointing at the commit ("HEAD -> main",
	// "origin/main", "tag: v1.0").
	Refs []string
}

// Field and record separators of the log format.
const (
	fieldSep  = "\x1f"
	logFormat = "--format=%H" + fieldSep + "%P" + fieldSep + "%an" + fieldSep + "%ae" + fieldSep + "%at" +
		fieldSep + "%D" + fieldSep + "%s"
)

// MaxLogPage bounds a page of history.
const MaxLogPage = 500

// LogOptions selects a page of history.
type LogOptions struct {
	Ref  string // a branch or a commit; empty: HEAD
	All  bool   // every branch, remote branches and tags
	Path string // only the commits that changed this file (renames followed)
	// Search keeps the commits whose message or author contains it
	// (case-insensitive); a commit hash finds that commit.
	Search string
	Skip   int
	Max    int
}

// isHash reports whether s looks like an abbreviated or full commit hash.
func isHash(s string) bool {
	if len(s) < 4 || len(s) > 64 {
		return false
	}
	for _, r := range s {
		if (r < '0' || r > '9') && (r < 'a' || r > 'f') && (r < 'A' || r > 'F') {
			return false
		}
	}
	return true
}

// Log reads a page of history. An empty repository has no history. A
// search returns a single page (Skip is ignored): the commits whose message
// or author contains the text, then the commit named by a hash.
func (g *Git) Log(ctx context.Context, dir string, o LogOptions) ([]Commit, error) {
	if o.Max <= 0 || o.Max > MaxLogPage {
		o.Max = MaxLogPage
	}
	if o.Skip < 0 {
		o.Skip = 0
	}
	base := []string{"log", "-z", logFormat, "--max-count=" + strconv.Itoa(o.Max)}
	var tail []string
	switch {
	case o.All:
		tail = append(tail, "--all")
	case o.Ref != "":
		if err := ValidateRef(o.Ref); err != nil {
			return nil, err
		}
		tail = append(tail, o.Ref)
	}
	if o.Path != "" {
		if err := checkRelative(o.Path); err != nil {
			return nil, err
		}
		tail = append([]string{"--follow"}, tail...)
	}
	search := strings.TrimSpace(o.Search)
	if search == "" {
		return g.logPage(ctx, dir, append(append(base, "--skip="+strconv.Itoa(o.Skip)), tail...), o.Path)
	}
	if len(search) > 200 || strings.ContainsAny(search, "\x00\r\n") {
		return nil, core.E(core.CodeInvalidArgument, nil, "field", "search")
	}
	// git combines --grep and --author with AND: two queries. Each value is
	// one argument, never read as an option.
	var found []Commit
	seen := map[string]bool{}
	for _, filter := range []string{"--grep=" + search, "--author=" + search} {
		args := append(append(append([]string{}, base...), "--regexp-ignore-case", "--fixed-strings", filter), tail...)
		page, err := g.logPage(ctx, dir, args, o.Path)
		if err != nil {
			return nil, err
		}
		for _, c := range page {
			if !seen[c.Hash] {
				seen[c.Hash] = true
				found = append(found, c)
			}
		}
	}
	slices.SortStableFunc(found, func(a, b Commit) int { return b.AuthorTime.Compare(a.AuthorTime) })
	if len(found) > o.Max {
		found = found[:o.Max]
	}
	if isHash(search) {
		if c, err := g.Show(ctx, dir, search); err == nil {
			found = append([]Commit{c}, removeHash(found, c.Hash)...)
		}
	}
	if found == nil {
		found = []Commit{}
	}
	return found, nil
}

func (g *Git) logPage(ctx context.Context, dir string, args []string, path string) ([]Commit, error) {
	c := command{kind: opRead, dir: dir, args: args, maxOutput: 32 << 20}
	if path != "" {
		c.paths = []string{path}
	}
	res, err := g.run(ctx, c)
	if err != nil {
		if unborn(err) {
			return []Commit{}, nil
		}
		return nil, err
	}
	return parseLog(res.Stdout)
}

func removeHash(list []Commit, hash string) []Commit {
	out := list[:0]
	for _, c := range list {
		if c.Hash != hash {
			out = append(out, c)
		}
	}
	return out
}

// unborn reports whether err says that the repository has no commit yet.
func unborn(err error) bool {
	out := strings.ToLower(core.AsAppError(err).Params["output"])
	return strings.Contains(out, "does not have any commits yet") ||
		strings.Contains(out, "bad default revision 'head'") ||
		strings.Contains(out, "ambiguous argument 'head'")
}

// Show reads one commit (hash, abbreviated hash or branch).
func (g *Git) Show(ctx context.Context, dir, rev string) (Commit, error) {
	if !isHash(rev) {
		if err := ValidateRef(rev); err != nil {
			return Commit{}, err
		}
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"log", "-z", "-1", logFormat, rev}})
	if err != nil {
		return Commit{}, err
	}
	commits, err := parseLog(res.Stdout)
	if err != nil {
		return Commit{}, err
	}
	if len(commits) == 0 {
		return Commit{}, core.E(core.CodeNotFound, nil)
	}
	return commits[0], nil
}

// LastCommit reads the commit of HEAD, if there is one.
func (g *Git) LastCommit(ctx context.Context, dir string) (Commit, bool, error) {
	list, err := g.Log(ctx, dir, LogOptions{Max: 1})
	if err != nil || len(list) == 0 {
		return Commit{}, false, err
	}
	return list[0], true, nil
}

// parseLog reads records of logFormat separated by NUL.
func parseLog(out string) ([]Commit, error) {
	commits := []Commit{}
	for rec := range strings.SplitSeq(out, "\x00") {
		rec = strings.TrimLeft(rec, "\n")
		if rec == "" {
			continue
		}
		f := strings.SplitN(rec, fieldSep, 7)
		if len(f) != 7 {
			return nil, malformed("log record with %d fields", len(f))
		}
		secs, err := strconv.ParseInt(f[4], 10, 64)
		if err != nil {
			return nil, malformed("log date %q", f[4])
		}
		c := Commit{
			Hash: f[0], AuthorName: f[2], AuthorEmail: f[3], AuthorTime: time.Unix(secs, 0),
			Subject: strings.TrimRight(f[6], "\n"), Parents: strings.Fields(f[1]),
		}
		if f[5] != "" {
			c.Refs = strings.Split(f[5], ", ")
		}
		commits = append(commits, c)
	}
	return commits, nil
}
