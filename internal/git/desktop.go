package git

import (
	"context"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
)

// scpURL is "user@host:path" (SSH).
var scpURL = regexp.MustCompile(`^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+:[A-Za-z0-9._~/-]+$`)

// ValidateCloneURL accepts the network URLs a clone may use: https and ssh
// URLs, and the SSH "user@host:path" form. Local paths, "file:", "ext::"
// transports and anything starting with "-" are refused.
func ValidateCloneURL(raw string) error {
	if len(raw) > 2048 || strings.HasPrefix(raw, "-") || strings.ContainsAny(raw, " \t\r\n\x00") {
		return core.E(core.CodeInvalidArgument, nil, "field", "url")
	}
	lower := strings.ToLower(raw)
	if strings.HasPrefix(lower, "https://") || strings.HasPrefix(lower, "ssh://") || scpURL.MatchString(raw) {
		return nil
	}
	return core.E(core.CodeInvalidArgument, nil, "field", "url")
}

// validFolderName checks the name of a folder to create.
func validFolderName(name string) error {
	if name == "" || name == "." || name == ".." || len(name) > 255 || strings.ContainsAny(name, `/\:*?"<>|`) ||
		strings.HasPrefix(name, "-") || strings.TrimSpace(name) != name {
		return core.E(core.CodeInvalidArgument, nil, "field", "name")
	}
	return nil
}

// newFolder returns parent/name, which must not exist yet; parent must.
func newFolder(parent, name string) (string, error) {
	if err := validFolderName(name); err != nil {
		return "", err
	}
	clean, err := pathguard.Clean(parent)
	if err != nil {
		return "", err
	}
	if fi, err := os.Stat(clean); err != nil || !fi.IsDir() {
		return "", core.E(core.CodePathNotFound, err, "path", parent)
	}
	dir := filepath.Join(clean, name)
	if _, err := os.Lstat(dir); err == nil {
		return "", core.E(core.CodeConflict, nil, "path", dir)
	}
	return dir, nil
}

// Clone clones url into parent/name and returns the folder.
func (g *Git) Clone(ctx context.Context, url, parent, name string, progress func(string)) (string, error) {
	if err := ValidateCloneURL(url); err != nil {
		return "", err
	}
	return g.clone(ctx, url, parent, name, progress)
}

// clone runs the clone of a URL already checked (tests clone local paths).
func (g *Git) clone(ctx context.Context, url, parent, name string, progress func(string)) (string, error) {
	dir, err := newFolder(parent, name)
	if err != nil {
		return "", err
	}
	_, err = g.run(ctx, command{kind: opNetwork, dir: filepath.Dir(dir), args: []string{"clone", "--progress", "--", url, name}, progress: progress})
	if err != nil {
		// A failed clone may leave an empty folder behind.
		if entries, rerr := os.ReadDir(dir); rerr == nil && len(entries) == 0 {
			_ = os.Remove(dir)
		}
		return "", err
	}
	return dir, nil
}

// Init creates parent/name and an empty repository in it, on branch.
func (g *Git) Init(ctx context.Context, parent, name, branch string) (string, error) {
	if err := ValidateRef(branch); err != nil {
		return "", err
	}
	dir, err := newFolder(parent, name)
	if err != nil {
		return "", err
	}
	if err := os.Mkdir(dir, 0o750); err != nil {
		return "", core.E(core.CodePathAccessDenied, err, "path", dir)
	}
	if _, err := g.run(ctx, command{kind: opWrite, dir: dir, args: []string{"init", "--initial-branch=" + branch}}); err != nil {
		return "", err
	}
	return dir, nil
}

// AddRemote adds a remote.
func (g *Git) AddRemote(ctx context.Context, dir, name, url string) error {
	if err := validRemote(name); err != nil {
		return err
	}
	if err := ValidateCloneURL(url); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"remote", "add", name, url}})
	return err
}

// SetRemoteURL changes the URL of a remote.
func (g *Git) SetRemoteURL(ctx context.Context, dir, name, url string) error {
	if err := validRemote(name); err != nil {
		return err
	}
	if err := ValidateCloneURL(url); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"remote", "set-url", name, url}})
	return err
}

// RenameRemote renames a remote.
func (g *Git) RenameRemote(ctx context.Context, dir, from, to string) error {
	for _, n := range []string{from, to} {
		if err := validRemote(n); err != nil {
			return err
		}
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"remote", "rename", from, to}})
	return err
}

// UndoLastCommit removes the last commit and keeps its changes staged. A
// commit already on a remote branch is kept (GIT_COMMIT_PUSHED).
func (g *Git) UndoLastCommit(ctx context.Context, dir string) error {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"branch", "-r", "--contains", "HEAD"}})
	if err != nil {
		return err
	}
	if strings.TrimSpace(res.Stdout) != "" {
		return core.E(core.CodeGitCommitPushed, nil)
	}
	parent, err := g.run(ctx, command{kind: opRead, dir: dir, exitOK: []int{1, 128}, args: []string{"rev-parse", "--verify", "-q", "HEAD~1"}})
	if err != nil {
		return err
	}
	if strings.TrimSpace(parent.Stdout) == "" {
		// The first commit: the branch becomes unborn again.
		_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"update-ref", "-d", "HEAD"}})
		return err
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"reset", "--soft", "HEAD~1"}})
	return err
}

func checkHash(h string) error {
	if !isHash(h) {
		return core.E(core.CodeInvalidArgument, nil, "field", "commit")
	}
	return nil
}

// CherryPick applies a commit on the current branch.
func (g *Git) CherryPick(ctx context.Context, dir, hash string) error {
	if err := checkHash(hash); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"cherry-pick", hash}})
	return err
}

// Revert creates a commit that undoes another one.
func (g *Git) Revert(ctx context.Context, dir, hash string) error {
	if err := checkHash(hash); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"revert", "--no-edit", hash}})
	return err
}

// CreateTag tags a commit; with a message, the tag is annotated.
func (g *Git) CreateTag(ctx context.Context, dir, name, hash, message string) error {
	if err := ValidateRef(name); err != nil {
		return err
	}
	if err := checkHash(hash); err != nil {
		return err
	}
	if strings.ContainsRune(message, 0) || len(message) > MaxMessage {
		return core.E(core.CodeInvalidArgument, nil, "field", "message")
	}
	args := []string{"tag", name, hash}
	if message != "" {
		args = []string{"tag", "-a", "-m", message, name, hash}
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: args})
	return err
}

// Merge merges a branch into the current one. With squash, the changes are
// staged and the commit is left to the user.
func (g *Git) Merge(ctx context.Context, dir, branch string, squash bool) error {
	if err := ValidateRef(branch); err != nil {
		return err
	}
	args := []string{"merge", "--no-edit", branch}
	if squash {
		args = []string{"merge", "--squash", branch}
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: args})
	return err
}

// Rebase replays the current branch on another one.
func (g *Git) Rebase(ctx context.Context, dir, onto string) error {
	if err := ValidateRef(onto); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"rebase", onto}, editor: true})
	return err
}

// Continue or abort the operation in progress.
func (g *Git) Continue(ctx context.Context, dir string, abort bool) error {
	state, err := g.ReadState(ctx, dir)
	if err != nil {
		return err
	}
	var args []string
	switch state.Operation {
	case OperationMerge:
		args = []string{"merge", "--continue"}
	case OperationRebase:
		args = []string{"rebase", "--continue"}
	case OperationCherryPick:
		args = []string{"cherry-pick", "--continue"}
	case OperationRevert:
		args = []string{"revert", "--continue"}
	default:
		return core.E(core.CodeConflict, nil)
	}
	if abort {
		args[1] = "--abort"
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: args, editor: true})
	return err
}

// ResolveConflict keeps one side of a file in conflict ("ours" or
// "theirs") and marks it resolved.
func (g *Git) ResolveConflict(ctx context.Context, dir, path, side string) error {
	if err := checkRelative(path); err != nil {
		return err
	}
	if side != "ours" && side != "theirs" {
		return core.E(core.CodeInvalidArgument, nil, "field", "side")
	}
	if _, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"checkout", "--" + side}, paths: []string{path}}); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"add"}, paths: []string{path}})
	return err
}

// BranchComparison is what a branch has that another one has not.
type BranchComparison struct {
	Ahead  int // commits of head missing from base
	Behind int // commits of base missing from head
	// Commits of head not in base (100 at most).
	Commits []Commit
	// Files changed between the merge base and head.
	Files []FileDiff
}

// CompareBranches compares head with base.
func (g *Git) CompareBranches(ctx context.Context, dir, base, head string) (BranchComparison, error) {
	for _, r := range []string{base, head} {
		if err := ValidateRef(r); err != nil {
			return BranchComparison{}, err
		}
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"rev-list", "--left-right", "--count", base + "..." + head}})
	if err != nil {
		return BranchComparison{}, err
	}
	var out BranchComparison
	f := strings.Fields(res.Stdout)
	if len(f) == 2 {
		out.Behind, _ = strconv.Atoi(f[0])
		out.Ahead, _ = strconv.Atoi(f[1])
	}
	if out.Commits, err = g.logPage(ctx, dir, []string{"log", "-z", logFormat, "--max-count=100", base + ".." + head}, ""); err != nil {
		return BranchComparison{}, err
	}
	diff, err := g.run(ctx, command{kind: opRead, dir: dir, maxOutput: maxDiff, args: append(append([]string{}, diffArgs...), base+"..."+head)})
	if err != nil {
		return BranchComparison{}, err
	}
	if out.Files, err = ParsePatch(diff.Stdout); err != nil {
		return BranchComparison{}, err
	}
	if len(diff.Stdout) > 4*LargeDiff {
		for i := range out.Files {
			out.Files[i].Hunks = nil
		}
	}
	return out, nil
}

// Ignore appends a pattern to the .gitignore of the repository.
func (g *Git) Ignore(ctx context.Context, dir, pattern string) error {
	pattern = strings.TrimSpace(pattern)
	if pattern == "" || len(pattern) > 512 || strings.ContainsAny(pattern, "\r\n\x00") {
		return core.E(core.CodeInvalidArgument, nil, "field", "pattern")
	}
	unlock, err := g.locks.lock(ctx, dir)
	if err != nil {
		return err
	}
	defer unlock()
	path := filepath.Join(dir, ".gitignore")
	data, err := os.ReadFile(path) //nolint:gosec // the repository folder is resolved by the caller
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return core.E(core.CodePathAccessDenied, err, "path", path)
	}
	for line := range strings.SplitSeq(string(data), "\n") {
		if strings.TrimSpace(line) == pattern {
			return nil
		}
	}
	if len(data) > 0 && !strings.HasSuffix(string(data), "\n") {
		data = append(data, '\n')
	}
	data = append(data, []byte(pattern+"\n")...)
	if err := os.WriteFile(path, data, 0o644); err != nil { //nolint:gosec // .gitignore is a regular file of the project
		return core.E(core.CodePathAccessDenied, err, "path", path)
	}
	return nil
}

// LeftChangesPrefix starts the message of a stash made when leaving a
// branch with changes ("Leave my changes").
const LeftChangesPrefix = "NEXORA: changes left on "

// LeftChanges returns the stash left on branch, or -1.
func (g *Git) LeftChanges(ctx context.Context, dir, branch string) (int, error) {
	list, err := g.Stashes(ctx, dir)
	if err != nil {
		return -1, err
	}
	for _, s := range list {
		if strings.HasSuffix(s.Message, LeftChangesPrefix+branch) {
			return s.Index, nil
		}
	}
	return -1, nil
}

// HeadOf resolves a reference to its commit ("" when it does not exist).
func (g *Git) HeadOf(ctx context.Context, dir, ref string) (string, error) {
	if err := ValidateRef(ref); err != nil {
		return "", err
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, exitOK: []int{1}, args: []string{"rev-parse", "--verify", "-q", ref}})
	if err != nil {
		return "", err
	}
	return strings.TrimSpace(res.Stdout), nil
}
