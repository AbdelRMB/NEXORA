package git

import (
	"context"
	"strconv"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Branch is a local or remote branch.
type Branch struct {
	Name     string // "main", "origin/main"
	Remote   bool
	Current  bool
	Commit   string
	Upstream string // "origin/main"
	// UpstreamGone is true when the upstream branch was deleted.
	UpstreamGone   bool
	HasAheadBehind bool
	Ahead          int
	Behind         int
	Date           time.Time
	Author         string
	Subject        string
}

const branchFormat = "--format=%(refname)" + fieldSep + "%(objectname)" + fieldSep + "%(upstream:short)" + fieldSep +
	"%(upstream:track,nobracket)" + fieldSep + "%(committerdate:unix)" + fieldSep + "%(authorname)" + fieldSep +
	"%(HEAD)" + fieldSep + "%(subject)"

// Branches lists the local and remote branches, most recent first.
func (g *Git) Branches(ctx context.Context, dir string) ([]Branch, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, maxOutput: 16 << 20, args: []string{
		"for-each-ref", "--sort=-committerdate", branchFormat, "refs/heads", "refs/remotes",
	}})
	if err != nil {
		return nil, err
	}
	return parseBranches(res.Stdout), nil
}

func parseBranches(out string) []Branch {
	list := []Branch{}
	for line := range strings.SplitSeq(out, "\n") {
		f := strings.SplitN(strings.TrimRight(line, "\r"), fieldSep, 8)
		if len(f) != 8 {
			continue
		}
		b := Branch{Commit: f[1], Upstream: f[2], Author: f[5], Current: f[6] == "*", Subject: f[7]}
		switch {
		case strings.HasPrefix(f[0], "refs/heads/"):
			b.Name = strings.TrimPrefix(f[0], "refs/heads/")
		case strings.HasPrefix(f[0], "refs/remotes/"):
			b.Name, b.Remote = strings.TrimPrefix(f[0], "refs/remotes/"), true
			if strings.HasSuffix(b.Name, "/HEAD") {
				continue
			}
		default:
			continue
		}
		if secs, err := strconv.ParseInt(f[4], 10, 64); err == nil {
			b.Date = time.Unix(secs, 0)
		}
		track := f[3]
		if track == "gone" {
			b.UpstreamGone = true
		} else if b.Upstream != "" {
			b.HasAheadBehind = true
			for part := range strings.SplitSeq(track, ", ") {
				if n, ok := strings.CutPrefix(part, "ahead "); ok {
					b.Ahead, _ = strconv.Atoi(n)
				}
				if n, ok := strings.CutPrefix(part, "behind "); ok {
					b.Behind, _ = strconv.Atoi(n)
				}
			}
		}
		list = append(list, b)
	}
	return list
}

// branchExists reports whether refs/heads/name exists.
func (g *Git) branchExists(ctx context.Context, dir, name string) (bool, error) {
	res, err := g.run(ctx, command{kind: opRead, dir: dir, exitOK: []int{1}, args: []string{
		"rev-parse", "--verify", "-q", "refs/heads/" + name,
	}})
	if err != nil {
		return false, err
	}
	return strings.TrimSpace(res.Stdout) != "", nil
}

// Switch checks a local branch out. Local changes follow when git can carry
// them, otherwise GIT_DIRTY.
func (g *Git) Switch(ctx context.Context, dir, branch string) error {
	if err := ValidateRef(branch); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"switch", "--no-guess", branch}})
	return err
}

// SwitchRemote creates a local branch that tracks a remote branch
// ("origin/feature" → "feature") and checks it out. When the local branch
// exists, it is checked out instead.
func (g *Git) SwitchRemote(ctx context.Context, dir, remoteBranch string) (string, error) {
	if err := ValidateRef(remoteBranch); err != nil {
		return "", err
	}
	_, local, ok := strings.Cut(remoteBranch, "/")
	if !ok || local == "" {
		return "", core.E(core.CodeGitRefInvalid, nil, "ref", remoteBranch)
	}
	exists, err := g.branchExists(ctx, dir, local)
	if err != nil {
		return "", err
	}
	if exists {
		return local, g.Switch(ctx, dir, local)
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{
		"switch", "--create", local, "--track", "refs/remotes/" + remoteBranch,
	}})
	return local, err
}

// CreateBranch creates a branch at start (empty: HEAD), and checks it out
// when checkout is true.
func (g *Git) CreateBranch(ctx context.Context, dir, name, start string, checkout bool) error {
	if err := ValidateRef(name); err != nil {
		return err
	}
	if start != "" && !isHash(start) {
		if err := ValidateRef(start); err != nil {
			return err
		}
	}
	exists, err := g.branchExists(ctx, dir, name)
	if err != nil {
		return err
	}
	if exists {
		return core.E(core.CodeGitBranchExists, nil, "branch", name)
	}
	args := []string{"branch", "--no-track", name}
	if checkout {
		args = []string{"switch", "--no-track", "--create", name}
	}
	if start != "" {
		args = append(args, start)
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: args})
	return err
}

// UnmergedCommits counts the commits of a local branch found on no other
// branch, remote branch or tag: they would be lost with the branch.
func (g *Git) UnmergedCommits(ctx context.Context, dir, name string) (int, error) {
	if err := ValidateRef(name); err != nil {
		return 0, err
	}
	res, err := g.run(ctx, command{kind: opRead, dir: dir, args: []string{
		"rev-list", "--count", "refs/heads/" + name, "--not", "--exclude=" + name, "--branches", "--remotes", "--tags",
	}})
	if err != nil {
		return 0, err
	}
	return strconv.Atoi(strings.TrimSpace(res.Stdout))
}

// DeleteBranch deletes a local branch. Without force, a branch with
// commits found nowhere else is kept: GIT_BRANCH_NOT_MERGED tells how many.
func (g *Git) DeleteBranch(ctx context.Context, dir, name string, force bool) error {
	if err := ValidateRef(name); err != nil {
		return err
	}
	if !force {
		n, err := g.UnmergedCommits(ctx, dir, name)
		if err != nil {
			return err
		}
		if n > 0 {
			return core.E(core.CodeGitBranchNotMerged, nil, "branch", name, "commits", strconv.Itoa(n))
		}
	}
	_, err := g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"branch", "-D", name}})
	return err
}

// DeleteRemoteBranch deletes a branch on its remote ("origin/feature").
func (g *Git) DeleteRemoteBranch(ctx context.Context, dir, remoteBranch string) error {
	if err := ValidateRef(remoteBranch); err != nil {
		return err
	}
	remote, branch, ok := strings.Cut(remoteBranch, "/")
	if !ok || branch == "" {
		return core.E(core.CodeGitRefInvalid, nil, "ref", remoteBranch)
	}
	if err := validRemote(remote); err != nil {
		return err
	}
	_, err := g.write(ctx, command{kind: opNetwork, dir: dir, args: []string{"push", remote, "--delete", "refs/heads/" + branch}})
	return err
}

// RenameBranch renames a local branch.
func (g *Git) RenameBranch(ctx context.Context, dir, from, to string) error {
	for _, n := range []string{from, to} {
		if err := ValidateRef(n); err != nil {
			return err
		}
	}
	if from == to {
		return nil
	}
	exists, err := g.branchExists(ctx, dir, to)
	if err != nil {
		return err
	}
	if exists {
		return core.E(core.CodeGitBranchExists, nil, "branch", to)
	}
	_, err = g.write(ctx, command{kind: opWrite, dir: dir, args: []string{"branch", "-m", from, to}})
	return err
}
