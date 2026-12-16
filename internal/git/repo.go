package git

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Operation is an operation in progress in a repository, left by git when
// it stops for the user (conflicts, rebase steps, bisect).
type Operation string

// Operations in progress.
const (
	OperationNone       Operation = ""
	OperationMerge      Operation = "merge"
	OperationRebase     Operation = "rebase"
	OperationCherryPick Operation = "cherry-pick"
	OperationRevert     Operation = "revert"
	OperationBisect     Operation = "bisect"
)

// operationMarkers are the files and folders whose presence in the git
// directory reveals an operation, in the order they are checked.
var operationMarkers = []struct {
	path string
	op   Operation
}{
	{"rebase-merge", OperationRebase},
	{"rebase-apply", OperationRebase},
	{"MERGE_HEAD", OperationMerge},
	{"CHERRY_PICK_HEAD", OperationCherryPick},
	{"REVERT_HEAD", OperationRevert},
	{"BISECT_LOG", OperationBisect},
}

// gitPaths resolves paths of the git directory ("git rev-parse --git-path"),
// which also works in worktrees and submodules.
func (g *Git) gitPaths(ctx context.Context, dir string, names ...string) ([]string, error) {
	args := []string{"rev-parse"}
	for _, n := range names {
		args = append(args, "--git-path", n)
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: args})
	if err != nil {
		return nil, err
	}
	lines := strings.Split(strings.TrimRight(res.Stdout, "\r\n"), "\n")
	if len(lines) != len(names) {
		return nil, malformed("git-path: %d lines for %d names", len(lines), len(names))
	}
	for i, l := range lines {
		l = strings.TrimRight(l, "\r")
		if !filepath.IsAbs(l) {
			l = filepath.Join(dir, l)
		}
		lines[i] = filepath.Clean(l)
	}
	return lines, nil
}

// State is what the status does not say about a repository.
type State struct {
	Operation Operation
	// FetchedAt is the time of the last fetch (FETCH_HEAD), zero if never.
	FetchedAt time.Time
}

// ReadState reads the operation in progress and the time of the last fetch.
func (g *Git) ReadState(ctx context.Context, dir string) (State, error) {
	names := make([]string, 0, len(operationMarkers)+1)
	for _, m := range operationMarkers {
		names = append(names, m.path)
	}
	names = append(names, "FETCH_HEAD")
	paths, err := g.gitPaths(ctx, dir, names...)
	if err != nil {
		return State{}, err
	}
	var s State
	for i, m := range operationMarkers {
		if _, err := os.Stat(paths[i]); err == nil {
			s.Operation = m.op
			break
		}
	}
	if fi, err := os.Stat(paths[len(paths)-1]); err == nil {
		s.FetchedAt = fi.ModTime()
	}
	return s, nil
}

// Identity is the author of the next commits.
type Identity struct {
	Name  string
	Email string
}

// ReadIdentity reads the effective user.name and user.email (all scopes).
func (g *Git) ReadIdentity(ctx context.Context, dir string) (Identity, error) {
	var id Identity
	for key, dest := range map[string]*string{"user.name": &id.Name, "user.email": &id.Email} {
		res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"config", "--get", key}, exitOK: []int{1}})
		if err != nil {
			return Identity{}, err
		}
		*dest = strings.TrimSpace(res.Stdout)
	}
	return id, nil
}

// maxIdentity bounds a name or an e-mail address.
const maxIdentity = 200

// SetIdentity writes user.name and user.email for the repository, or for
// the user (global).
func (g *Git) SetIdentity(ctx context.Context, dir string, id Identity, global bool) error {
	id.Name, id.Email = strings.TrimSpace(id.Name), strings.TrimSpace(id.Email)
	for _, v := range []string{id.Name, id.Email} {
		if v == "" || len(v) > maxIdentity || strings.ContainsAny(v, "\r\n\x00<>") {
			return core.E(core.CodeInvalidArgument, nil, "field", "identity")
		}
	}
	if !strings.Contains(id.Email, "@") {
		return core.E(core.CodeInvalidArgument, nil, "field", "email")
	}
	scope := "--local"
	if global {
		scope = "--global"
	}
	for _, kv := range [][2]string{{"user.name", id.Name}, {"user.email", id.Email}} {
		// The value follows the key: git never reads it as an option.
		if _, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"config", scope, kv[0], kv[1]}}); err != nil {
			return err
		}
	}
	return nil
}

// Remote is a remote of a repository, URLs as git resolves them
// (insteadOf applied).
type Remote struct {
	Name     string
	FetchURL string
	PushURL  string
}

// Remotes lists the remotes ("git remote -v"), credentials removed.
func (g *Git) Remotes(ctx context.Context, dir string) ([]Remote, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"remote", "-v"}})
	if err != nil {
		return nil, err
	}
	return parseRemotes(res.Stdout), nil
}

// parseRemotes reads "name<TAB>url (fetch|push)" lines.
func parseRemotes(out string) []Remote {
	var list []Remote
	index := map[string]int{}
	for line := range strings.SplitSeq(out, "\n") {
		name, rest, ok := strings.Cut(strings.TrimRight(line, "\r"), "\t")
		if !ok {
			continue
		}
		i := strings.LastIndexByte(rest, ' ')
		if i < 0 {
			continue
		}
		url, kind := Redact(rest[:i]), rest[i+1:]
		at, seen := index[name]
		if !seen {
			at = len(list)
			index[name] = at
			list = append(list, Remote{Name: name})
		}
		switch kind {
		case "(fetch)":
			list[at].FetchURL = url
		case "(push)":
			list[at].PushURL = url
		}
	}
	for i := range list {
		if list[i].PushURL == list[i].FetchURL {
			list[i].PushURL = ""
		}
	}
	return list
}

// Size describes how big a repository is.
type Size struct {
	TrackedFiles int
	// GitBytes is the size of the objects (loose and packed).
	GitBytes int64
}

// Large repositories: above these, the interface warns and the status no
// longer lists every untracked file.
const (
	LargeTrackedFiles = 50_000
	LargeGitBytes     = 2 << 30
)

// Large reports whether the repository is large.
func (s Size) Large() bool { return s.TrackedFiles >= LargeTrackedFiles || s.GitBytes >= LargeGitBytes }

// ReadSize counts the tracked files and the size of the objects.
func (g *Git) ReadSize(ctx context.Context, dir string) (Size, error) {
	var s Size
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"ls-files", "-z"}, maxOutput: 256 << 20})
	if err != nil {
		return Size{}, err
	}
	s.TrackedFiles = strings.Count(res.Stdout, "\x00")
	res, err = g.run(ctx, command{kind: opRead, dir: dir, args: []string{"count-objects", "-v"}})
	if err != nil {
		return Size{}, err
	}
	for line := range strings.SplitSeq(res.Stdout, "\n") {
		k, v, ok := strings.Cut(strings.TrimSpace(line), ": ")
		if !ok || (k != "size" && k != "size-pack") {
			continue
		}
		if kib, err := strconv.ParseInt(v, 10, 64); err == nil {
			s.GitBytes += kib << 10
		}
	}
	return s, nil
}
