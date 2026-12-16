package git

import (
	"context"
	"strconv"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Stash is an entry of the stash list. Index 0 is the most recent.
type Stash struct {
	Index   int
	Commit  string
	Date    time.Time
	Message string
}

// MaxStashes bounds the stash list.
const MaxStashes = 500

// StashOptions selects what a stash keeps.
type StashOptions struct {
	Message string
	// Untracked also stashes the untracked files.
	Untracked bool
	// StagedOnly stashes only the staged changes (git 2.35 or later).
	StagedOnly bool
}

// StashPush puts the local changes aside.
func (g *Git) StashPush(ctx context.Context, dir string, o StashOptions) error {
	if len(o.Message) > MaxMessage || strings.ContainsAny(o.Message, "\x00\r\n") {
		return core.E(core.CodeInvalidArgument, nil, "field", "message")
	}
	args := []string{"stash", "push"}
	if o.Untracked {
		args = append(args, "--include-untracked")
	}
	if o.StagedOnly {
		args = append(args, "--staged")
	}
	if o.Message != "" {
		args = append(args, "--message", o.Message)
	}
	res, err := g.write(ctx, command{kind: opWrite, dir: dir, args: args})
	if err == nil && strings.Contains(res.Stdout, "No local changes to save") {
		return core.E(core.CodeGitNothingToCommit, nil)
	}
	return err
}

// Stashes lists the stash entries.
func (g *Git) Stashes(ctx context.Context, dir string) ([]Stash, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{
		"stash", "list", "-z", "--max-count=" + strconv.Itoa(MaxStashes),
		"--format=%gd" + fieldSep + "%H" + fieldSep + "%ct" + fieldSep + "%gs",
	}})
	if err != nil {
		if unborn(err) {
			return []Stash{}, nil
		}
		return nil, err
	}
	list := []Stash{}
	for rec := range strings.SplitSeq(res.Stdout, "\x00") {
		f := strings.SplitN(strings.TrimLeft(rec, "\n"), fieldSep, 4)
		if len(f) != 4 {
			continue
		}
		n := strings.TrimSuffix(strings.TrimPrefix(f[0], "stash@{"), "}")
		index, err := strconv.Atoi(n)
		if err != nil {
			continue
		}
		s := Stash{Index: index, Commit: f[1], Message: f[3]}
		if secs, err := strconv.ParseInt(f[2], 10, 64); err == nil {
			s.Date = time.Unix(secs, 0)
		}
		list = append(list, s)
	}
	return list, nil
}

// stashRef names an entry; the index is validated first.
func stashRef(index int) (string, error) {
	if index < 0 || index >= MaxStashes {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "stash")
	}
	return "stash@{" + strconv.Itoa(index) + "}", nil
}

// StashDiff reads the changes kept in an entry (tracked files).
func (g *Git) StashDiff(ctx context.Context, dir string, index int) ([]FileDiff, error) {
	ref, err := stashRef(index)
	if err != nil {
		return nil, err
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, maxOutput: maxDiff, args: []string{
		"stash", "show", "--patch", "--no-color", "--no-ext-diff", "-M", "--src-prefix=a/", "--dst-prefix=b/", ref,
	}})
	if err != nil {
		return nil, err
	}
	return ParsePatch(res.Stdout)
}

// StashApply restores an entry; pop also removes it when there was no
// conflict.
func (g *Git) StashApply(ctx context.Context, dir string, index int, pop bool) error {
	ref, err := stashRef(index)
	if err != nil {
		return err
	}
	sub := "apply"
	if pop {
		sub = "pop"
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"stash", sub, ref}})
	return err
}

// StashDrop deletes an entry.
func (g *Git) StashDrop(ctx context.Context, dir string, index int) error {
	ref, err := stashRef(index)
	if err != nil {
		return err
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"stash", "drop", ref}})
	return err
}
