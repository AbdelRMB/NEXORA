package git

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// MaxPaths bounds the paths of one operation.
const MaxPaths = 10_000

// MaxMessage bounds a commit or stash message, in bytes.
const MaxMessage = 64 << 10

// pathspecs checks user paths and returns them as a NUL-separated list for
// "--pathspec-from-file=- --pathspec-file-nul": no command line limit, and
// GIT_LITERAL_PATHSPECS keeps every character literal.
func pathspecs(paths []string) (*strings.Reader, error) {
	if len(paths) == 0 || len(paths) > MaxPaths {
		return nil, core.E(core.CodeInvalidArgument, nil, "field", "paths")
	}
	for _, p := range paths {
		if err := checkRelative(p); err != nil {
			return nil, err
		}
	}
	return strings.NewReader(strings.Join(paths, "\x00")), nil
}

var pathspecFromStdin = []string{"--pathspec-from-file=-", "--pathspec-file-nul"}

// Stage adds the changes of paths to the index (new and deleted files
// included).
func (g *Git) Stage(ctx context.Context, dir string, paths []string) error {
	in, err := pathspecs(paths)
	if err != nil {
		return err
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: append([]string{"add", "-A"}, pathspecFromStdin...), stdin: in, literal: true})
	return err
}

// StageAll adds every change, untracked files included.
func (g *Git) StageAll(ctx context.Context, dir string) error {
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"add", "-A"}})
	return err
}

// hasHead reports whether the repository has a commit.
func (g *Git) hasHead(ctx context.Context, dir string) (bool, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"rev-parse", "--verify", "-q", "HEAD"}, exitOK: []int{1}})
	if err != nil {
		return false, err
	}
	return strings.TrimSpace(res.Stdout) != "", nil
}

// Unstage removes the changes of paths from the index; the working tree
// keeps them.
func (g *Git) Unstage(ctx context.Context, dir string, paths []string) error {
	in, err := pathspecs(paths)
	if err != nil {
		return err
	}
	head, err := g.hasHead(ctx, dir)
	if err != nil {
		return err
	}
	if !head {
		// No commit to restore from: the files leave the index.
		_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"rm", "--cached", "-r", "-q"}, paths: paths})
		return err
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: append([]string{"restore", "--staged"}, pathspecFromStdin...), stdin: in, literal: true})
	return err
}

// Commit records the staged changes. The message goes through the standard
// input, never the command line; hooks run and signing follows the user's
// configuration. It returns the new commit.
func (g *Git) Commit(ctx context.Context, dir, message string, amend bool) (string, error) {
	if strings.TrimSpace(message) == "" || len(message) > MaxMessage || strings.ContainsRune(message, 0) {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "message")
	}
	args := []string{"commit", "-F", "-"}
	if amend {
		args = append(args, "--amend")
	}
	if _, err := g.write(ctx, command{kind: opWrite, dir: dir, args: args, stdin: strings.NewReader(message)}); err != nil {
		return "", err
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{"rev-parse", "HEAD"}})
	if err != nil {
		return "", err
	}
	return strings.TrimSpace(res.Stdout), nil
}

// trash moves a file to the recycle bin (replaced in tests).
var trash = platform.MoveToTrash

// Discard throws away the unstaged changes of tracked paths and moves the
// untracked ones to the recycle bin. Without a recycle bin, untracked files
// are deleted only when permanent is true (the user was told).
func (g *Git) Discard(ctx context.Context, dir string, tracked, untracked []string, permanent bool) error {
	if len(tracked) > 0 {
		in, err := pathspecs(tracked)
		if err != nil {
			return err
		}
		if _, err := g.write(ctx, command{kind: opWrite, dir: dir, args: append([]string{"restore", "--worktree"}, pathspecFromStdin...), stdin: in, literal: true}); err != nil {
			return err
		}
	}
	if len(untracked) > MaxPaths {
		return core.E(core.CodeInvalidArgument, nil, "field", "paths")
	}
	for _, rel := range untracked {
		if err := checkRelative(rel); err != nil {
			return err
		}
		// The repository itself ("." or "a/.."): compared before resolution,
		// because the resolved root can differ from dir (8.3 short names,
		// links), which would let the whole repository be deleted.
		if filepath.Clean(rel) == "." {
			return core.E(core.CodePathInvalid, nil)
		}
		full, err := RepoFile(dir, rel)
		if err != nil {
			return err
		}
		if full == filepath.Clean(dir) {
			return core.E(core.CodePathInvalid, nil)
		}
		err = trash(full)
		if errors.Is(err, platform.ErrTrashUnsupported) && permanent {
			err = os.RemoveAll(full)
		}
		if err != nil {
			return core.E(core.CodeTrashFailed, err, "path", rel)
		}
	}
	return nil
}

// validRemote checks a remote name supplied by the user.
func validRemote(name string) error {
	if !validRef(name) {
		return core.E(core.CodeGitRefInvalid, nil, "ref", name)
	}
	return nil
}

// Fetch downloads the commits of a remote ("" for every remote) and
// removes the remote branches deleted there. progress receives the lines
// git prints.
func (g *Git) Fetch(ctx context.Context, dir, remote string, progress func(string)) error {
	args := []string{"fetch", "--prune", "--progress"}
	if remote == "" {
		args = append(args, "--all")
	} else {
		if err := validRemote(remote); err != nil {
			return err
		}
		args = append(args, remote)
	}
	_, err := g.write(ctx, command{kind: opNetwork, dir: dir, args: args, progress: progress})
	return err
}

// PullStrategy is how pull joins the remote commits.
type PullStrategy string

// Pull strategies.
const (
	PullFastForward PullStrategy = "ff-only"
	PullRebase      PullStrategy = "rebase"
	PullMerge       PullStrategy = "merge"
)

// Pull fetches the upstream branch and joins it. With autostash, local
// changes are put aside and restored afterwards.
func (g *Git) Pull(ctx context.Context, dir string, strategy PullStrategy, autostash bool, progress func(string)) error {
	args := []string{"pull", "--progress"}
	switch strategy {
	case PullRebase:
		args = append(args, "--rebase")
	case PullMerge:
		args = append(args, "--no-rebase", "--no-edit")
	case PullFastForward, "":
		args = append(args, "--ff-only")
	default:
		return core.E(core.CodeInvalidArgument, nil, "field", "strategy")
	}
	if autostash {
		args = append(args, "--autostash")
	}
	_, err := g.write(ctx, command{kind: opNetwork, dir: dir, args: args, progress: progress})
	return err
}

// PushOptions selects how to push the current branch.
type PushOptions struct {
	// SetUpstream publishes the branch to Remote under the same name and
	// makes it the upstream.
	SetUpstream bool
	Remote      string
	// ForceWithLease replaces the remote branch only if it is still where
	// it was last fetched.
	ForceWithLease bool
	// Tags also pushes the annotated tags of the pushed commits.
	Tags bool
}

// Push sends the current branch.
func (g *Git) Push(ctx context.Context, dir string, o PushOptions, progress func(string)) error {
	args := []string{"push", "--progress"}
	if o.ForceWithLease {
		args = append(args, "--force-with-lease")
	}
	if o.Tags {
		args = append(args, "--follow-tags")
	}
	if o.SetUpstream {
		remote := o.Remote
		if remote == "" {
			remote = "origin"
		}
		if err := validRemote(remote); err != nil {
			return err
		}
		args = append(args, "--set-upstream", remote, "HEAD")
	}
	_, err := g.write(ctx, command{kind: opNetwork, dir: dir, args: args, progress: progress})
	return err
}
