package git

import (
	"context"
	"os"
	"path/filepath"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
)

// LargeDiff is the patch size above which a diff is only read on demand.
const LargeDiff = 1 << 20

// maxDiff bounds a patch read on demand.
const maxDiff = 64 << 20

// DiffOptions selects the diff of one file.
type DiffOptions struct {
	Path string
	// Staged compares the index with HEAD; otherwise the working tree with
	// the index.
	Staged bool
	// Untracked compares an untracked file with nothing.
	Untracked        bool
	IgnoreWhitespace bool
	// Full reads a diff larger than LargeDiff.
	Full bool
}

// Diff is the diff of a file, or the reason it is not shown.
type Diff struct {
	File FileDiff
	// TooLarge is true when the patch exceeds LargeDiff and Full was not
	// asked: File then has no hunk.
	TooLarge bool
	Size     int
}

var diffArgs = []string{"diff", "--patch", "--no-color", "--no-ext-diff", "-M", "--src-prefix=a/", "--dst-prefix=b/"}

// FileDiff reads the diff of one changed file.
func (g *Git) FileDiff(ctx context.Context, dir string, o DiffOptions) (Diff, error) {
	if err := checkRelative(o.Path); err != nil {
		return Diff{}, err
	}
	args := append([]string{}, diffArgs...)
	if o.IgnoreWhitespace {
		args = append(args, "--ignore-all-space")
	}
	c := command{kind: opRead, dir: dir, maxOutput: maxDiff}
	switch {
	case o.Untracked:
		// "git diff --no-index" exits with 1 when the files differ.
		args = append(args, "--no-index")
		c.exitOK = []int{1}
		c.paths = []string{os.DevNull, filepath.ToSlash(o.Path)}
	case o.Staged:
		args = append(args, "--cached")
		c.paths = []string{o.Path}
	default:
		c.paths = []string{o.Path}
	}
	c.args = args
	res, err := g.run(ctx, c)
	if err != nil {
		return Diff{}, err
	}
	d := Diff{Size: len(res.Stdout)}
	if d.Size > LargeDiff && !o.Full {
		d.TooLarge = true
		d.File = FileDiff{Path: o.Path, OldPath: o.Path, Status: FileModified}
		return d, nil
	}
	files, err := ParsePatch(res.Stdout)
	if err != nil {
		return Diff{}, err
	}
	if len(files) == 0 {
		d.File = FileDiff{Path: o.Path, OldPath: o.Path, Status: FileModified}
		return d, nil
	}
	d.File = files[0]
	if o.Untracked {
		d.File.Status, d.File.Path, d.File.OldPath = FileAdded, o.Path, o.Path
	}
	return d, nil
}

// CommitDiff reads the files changed by a commit, compared with its first
// parent. Large patches keep their file list without hunks.
func (g *Git) CommitDiff(ctx context.Context, dir, hash string) ([]FileDiff, bool, error) {
	if !isHash(hash) {
		return nil, false, core.E(core.CodeInvalidArgument, nil, "field", "commit")
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, maxOutput: maxDiff, args: []string{
		"show", "--format=", "--patch", "--no-color", "--no-ext-diff", "-M", "-m", "--first-parent",
		"--src-prefix=a/", "--dst-prefix=b/", hash,
	}})
	if err != nil {
		return nil, false, err
	}
	files, err := ParsePatch(res.Stdout)
	if err != nil {
		return nil, false, err
	}
	truncated := false
	if len(res.Stdout) > 4*LargeDiff {
		truncated = true
		for i := range files {
			files[i].Hunks = nil
		}
	}
	return files, truncated, nil
}

// maxFileVersion bounds a version read for a preview (images).
const maxFileVersion = 10 << 20

// FileVersions reads the two versions of a changed file, for a preview of
// images: before (HEAD, or the index for an unstaged change) and after (the
// index for a staged change, or the working tree). A missing side is nil.
func (g *Git) FileVersions(ctx context.Context, dir, path string, staged bool) (before, after []byte, err error) {
	if err := checkRelative(path); err != nil {
		return nil, nil, err
	}
	rel := filepath.ToSlash(path)
	beforeRev, afterRev := ":"+rel, ""
	if staged {
		beforeRev, afterRev = "HEAD:"+rel, ":"+rel
	}
	before = g.blob(ctx, dir, beforeRev)
	if afterRev != "" {
		after = g.blob(ctx, dir, afterRev)
	} else {
		full, err := RepoFile(dir, path)
		if err != nil {
			return before, nil, nil // deleted from the working tree
		}
		if fi, err := os.Stat(full); err == nil && fi.Size() <= maxFileVersion {
			after, _ = os.ReadFile(full) //nolint:gosec // path checked by pathguard
		}
	}
	return before, after, nil
}

// blob reads an object named by "rev:path" (":path" for the index), nil if
// it does not exist or is too large.
func (g *Git) blob(ctx context.Context, dir, spec string) []byte {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, raw: true, maxOutput: maxFileVersion, args: []string{"cat-file", "blob", spec}})
	if err != nil {
		return nil
	}
	return []byte(res.Stdout)
}

// RepoFile resolves a path of the repository at dir, links included: the
// result is always inside the repository.
func RepoFile(dir, rel string) (string, error) {
	guard, err := pathguard.New(dir)
	if err != nil {
		return "", err
	}
	return guard.Join(dir, rel)
}

// checkRelative refuses a path that is not relative to the repository.
func checkRelative(p string) error {
	if p == "" || filepath.IsAbs(p) || filepath.VolumeName(p) != "" || !filepath.IsLocal(p) {
		return core.E(core.CodePathInvalid, nil)
	}
	return nil
}
