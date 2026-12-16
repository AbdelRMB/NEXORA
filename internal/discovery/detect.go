package discovery

import (
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/git/config"
	"github.com/AbdelRMB/NEXORA/internal/github/remoteurl"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// Size limits of the files read during discovery.
const (
	maxHeadSize    = 4 << 10
	maxGitFileSize = 4 << 10
)

var errPlaceholder = errors.New("cloud placeholder not read")

// readSmall reads a small file, unless its content is not stored locally
// (cloud placeholder): reading it would download it.
func readSmall(path string, limit int64) ([]byte, error) {
	attrs, err := platform.Attributes(path)
	if err != nil {
		return nil, err
	}
	if attrs.IsPlaceholder() {
		return nil, errPlaceholder
	}
	f, err := os.Open(path) //nolint:gosec // path built by the walker from a listed folder
	if err != nil {
		return nil, err
	}
	defer f.Close() //nolint:errcheck // read-only
	return io.ReadAll(io.LimitReader(f, limit+1))
}

func isFile(path string) bool {
	info, err := os.Lstat(path)
	return err == nil && info.Mode().IsRegular()
}

func isDir(path string) bool {
	info, err := os.Lstat(path)
	return err == nil && info.IsDir()
}

// resolveGitPath resolves a path read from a Git file, relative to base.
func resolveGitPath(base, p string) string {
	p = filepath.FromSlash(strings.TrimSpace(p))
	if !filepath.IsAbs(p) {
		p = filepath.Join(base, p)
	}
	return filepath.Clean(p)
}

// detectRepository recognises the repository of dir from its ".git" entry
// (a folder, or a file pointing to the Git folder).
func detectRepository(dir string, dotGit fs.DirEntry) (*GitInfo, Kind, bool) {
	gitPath := filepath.Join(dir, ".git")
	info := &GitInfo{}
	kind := KindRepository
	switch {
	case dotGit.IsDir():
		info.GitDir = gitPath
		hasObjects := isDir(filepath.Join(gitPath, "objects")) || isFile(filepath.Join(gitPath, "commondir"))
		if !isFile(filepath.Join(gitPath, "HEAD")) || !hasObjects {
			return nil, "", false
		}
	case dotGit.Type().IsRegular():
		data, err := readSmall(gitPath, maxGitFileSize)
		if err != nil || len(data) > maxGitFileSize {
			return nil, "", false
		}
		target, ok := config.ParseGitFile(data)
		if !ok {
			return nil, "", false
		}
		info.GitDir = resolveGitPath(dir, target)
		if !isFile(filepath.Join(info.GitDir, "HEAD")) {
			return nil, "", false
		}
		kind = KindSubmodule
		if data, err := readSmall(filepath.Join(info.GitDir, "commondir"), maxGitFileSize); err == nil {
			info.CommonDir = resolveGitPath(info.GitDir, string(data))
			kind = KindWorktree
		}
	default:
		return nil, "", false
	}
	readGitMetadata(info)
	return info, kind, true
}

// detectBare recognises a bare repository: dir holds HEAD, objects/,
// refs/ and a configuration with core.bare = true.
func detectBare(dir string, names map[string]fs.DirEntry) (*GitInfo, bool) {
	head, objects, refs, cfg := names["HEAD"], names["objects"], names["refs"], names["config"]
	if head == nil || objects == nil || refs == nil || cfg == nil ||
		!head.Type().IsRegular() || !objects.IsDir() || !refs.IsDir() || !cfg.Type().IsRegular() {
		return nil, false
	}
	data, err := readSmall(filepath.Join(dir, "config"), config.MaxSize)
	if err != nil {
		return nil, false
	}
	c, err := config.Parse(data)
	if err != nil || !c.IsBare() {
		return nil, false
	}
	info := &GitInfo{GitDir: dir}
	readGitMetadata(info)
	return info, true
}

// readGitMetadata reads HEAD and the remotes. A missing or invalid file
// leaves the corresponding fields empty: the repository is still listed.
func readGitMetadata(info *GitInfo) {
	if data, err := readSmall(filepath.Join(info.GitDir, "HEAD"), maxHeadSize); err == nil {
		info.Head, _ = config.ParseHead(data)
	}
	common := info.GitDir
	if info.CommonDir != "" {
		common = info.CommonDir
	}
	data, err := readSmall(filepath.Join(common, "config"), config.MaxSize)
	if err != nil || len(data) > config.MaxSize {
		return
	}
	c, err := config.Parse(data)
	if err != nil {
		return
	}
	info.Includes = c.HasIncludes()
	remotes := c.Remotes()
	primary := slices.IndexFunc(remotes, func(r config.Remote) bool { return r.Name == "origin" })
	if primary < 0 && len(remotes) > 0 {
		primary = 0
	}
	for i, r := range remotes {
		ri := RemoteInfo{Name: r.Name, Primary: i == primary}
		if parsed, err := remoteurl.Parse(r.URLs[0]); err == nil {
			ri.Parsed, ri.FetchURL = parsed, parsed.Sanitized
		} else {
			ri.Parsed = remoteurl.Remote{Provider: remoteurl.ProviderOther}
		}
		if len(r.PushURLs) > 0 {
			if parsed, err := remoteurl.Parse(r.PushURLs[0]); err == nil {
				ri.PushURL = parsed.Sanitized
			}
		}
		info.Remotes = append(info.Remotes, ri)
	}
}

// lastActivity returns the latest modification time of the files Git
// updates on every operation.
func lastActivity(info *GitInfo) time.Time {
	common := info.GitDir
	if info.CommonDir != "" {
		common = info.CommonDir
	}
	var latest time.Time
	for _, p := range []string{
		filepath.Join(info.GitDir, "HEAD"),
		filepath.Join(info.GitDir, "index"),
		filepath.Join(info.GitDir, "logs", "HEAD"),
		filepath.Join(common, "FETCH_HEAD"),
	} {
		if st, err := os.Lstat(p); err == nil && st.ModTime().After(latest) {
			latest = st.ModTime()
		}
	}
	return latest
}

// technologies detects the technologies of a folder from its file names,
// and the frameworks listed in its package.json.
// workspaceFiles are the files that may declare a monorepo.
var workspaceFiles = map[string]bool{
	"pnpm-workspace.yaml": true, "package.json": true, "go.work": true, "cargo.toml": true,
	"settings.gradle": true, "settings.gradle.kts": true,
}

// workspaceOf detects the monorepo layout of dir, only when one of its
// files may declare it.
func workspaceOf(dir string, files []fs.DirEntry) projects.Workspace {
	for _, f := range files {
		if workspaceFiles[strings.ToLower(f.Name())] {
			return projects.DetectWorkspace(dir)
		}
	}
	return projects.Workspace{}
}

func technologies(dir string, files []fs.DirEntry) []projects.Detection {
	names := make([]string, 0, len(files))
	var manifest fs.DirEntry
	for _, f := range files {
		names = append(names, f.Name())
		if strings.EqualFold(f.Name(), "package.json") {
			manifest = f
		}
	}
	detections := projects.Detect(names)
	if manifest == nil || platform.EntryAttributes(manifest).IsPlaceholder() {
		return detections
	}
	data, err := readSmall(filepath.Join(dir, manifest.Name()), projects.MaxManifestSize)
	if err != nil {
		return detections
	}
	for _, fw := range projects.FrameworksFromPackageJSON(data) {
		if !slices.ContainsFunc(detections, func(d projects.Detection) bool { return d.Technology == fw }) {
			detections = append(detections, projects.Detection{Technology: fw, File: manifest.Name(), Strength: projects.Weak})
		}
	}
	return detections
}

func isProjectDetections(c Candidate) bool {
	return projects.IsProject(c.Technologies)
}
