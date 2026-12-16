package projects

import (
	"encoding/json"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

// Workspace is the monorepo layout of a project: the tool that declares
// it and the folders of its internal modules.
type Workspace struct {
	Kind    string   // "pnpm", "npm", "go", "cargo", "gradle"; "" when none
	Modules []string // folders relative to the project, with "/"
}

// maxModules bounds the modules listed for one project.
const maxModules = 500

// maxManifest bounds a workspace file read.
const maxManifest = 1 << 20

// DetectWorkspace reads the workspace files at the root of dir and lists
// the internal modules that exist. Globs ("packages/*") are expanded one
// level. Paths leaving the project are ignored.
func DetectWorkspace(dir string) Workspace {
	read := func(name string) string {
		path := filepath.Join(dir, name)
		info, err := os.Stat(path)
		if err != nil || info.Size() > maxManifest {
			return ""
		}
		data, err := os.ReadFile(path) //nolint:gosec // small manifest of a known project
		if err != nil {
			return ""
		}
		return string(data)
	}
	type source struct {
		kind  string
		parse func() []string
	}
	for _, src := range []source{
		{"pnpm", func() []string { return pnpmWorkspace(read("pnpm-workspace.yaml")) }},
		{"npm", func() []string { return npmWorkspaces(read("package.json")) }},
		{"go", func() []string { return goWork(read("go.work")) }},
		{"cargo", func() []string { return cargoWorkspace(read("Cargo.toml")) }},
		{"gradle", func() []string {
			if s := read("settings.gradle.kts"); s != "" {
				return gradleIncludes(s)
			}
			return gradleIncludes(read("settings.gradle"))
		}},
	} {
		patterns := src.parse()
		if len(patterns) == 0 {
			continue
		}
		if modules := expandModules(dir, patterns); len(modules) > 0 {
			return Workspace{Kind: src.kind, Modules: modules}
		}
	}
	return Workspace{}
}

var yamlListItem = regexp.MustCompile(`^\s*-\s*['"]?([^'"#]+?)['"]?\s*(#.*)?$`)

// pnpmWorkspace reads the "packages" list of pnpm-workspace.yaml.
func pnpmWorkspace(s string) []string {
	var out []string
	in := false
	for _, line := range strings.Split(s, "\n") {
		trimmed := strings.TrimSpace(line)
		switch {
		case strings.HasPrefix(line, "packages:"):
			in = true
		case in && yamlListItem.MatchString(line):
			out = append(out, yamlListItem.FindStringSubmatch(line)[1])
		case in && trimmed != "" && !strings.HasPrefix(trimmed, "#"):
			in = false
		}
	}
	return out
}

// npmWorkspaces reads the "workspaces" field of package.json (a list, or
// an object with "packages").
func npmWorkspaces(s string) []string {
	if s == "" {
		return nil
	}
	var pkg struct {
		Workspaces json.RawMessage `json:"workspaces"`
	}
	if json.Unmarshal([]byte(s), &pkg) != nil || len(pkg.Workspaces) == 0 {
		return nil
	}
	var list []string
	if json.Unmarshal(pkg.Workspaces, &list) == nil {
		return list
	}
	var obj struct {
		Packages []string `json:"packages"`
	}
	if json.Unmarshal(pkg.Workspaces, &obj) == nil {
		return obj.Packages
	}
	return nil
}

// goWork reads the "use" directives of go.work.
func goWork(s string) []string {
	var out []string
	block := false
	for _, line := range strings.Split(s, "\n") {
		line = strings.TrimSpace(strings.SplitN(line, "//", 2)[0])
		switch {
		case line == "use (":
			block = true
		case block && line == ")":
			block = false
		case block && line != "":
			out = append(out, strings.Trim(line, `"`))
		case strings.HasPrefix(line, "use "):
			out = append(out, strings.Trim(strings.TrimSpace(strings.TrimPrefix(line, "use ")), `"`))
		}
	}
	return out
}

var tomlString = regexp.MustCompile(`"([^"]+)"`)

// cargoWorkspace reads "members" in the [workspace] table of Cargo.toml.
func cargoWorkspace(s string) []string {
	start := strings.Index(s, "[workspace]")
	if start < 0 {
		return nil
	}
	section := s[start+len("[workspace]"):]
	if next := strings.Index(section, "\n["); next >= 0 {
		section = section[:next]
	}
	i := strings.Index(section, "members")
	if i < 0 {
		return nil
	}
	rest := section[i:]
	open, end := strings.Index(rest, "["), strings.Index(rest, "]")
	if open < 0 || end < open {
		return nil
	}
	var out []string
	for _, m := range tomlString.FindAllStringSubmatch(rest[open:end], -1) {
		out = append(out, m[1])
	}
	return out
}

var gradleProject = regexp.MustCompile(`['"]:?([A-Za-z0-9_.:-]+)['"]`)

// gradleIncludes reads the include statements of settings.gradle(.kts):
// project ":a:b" lives in folder "a/b".
func gradleIncludes(s string) []string {
	var out []string
	for _, line := range strings.Split(s, "\n") {
		line = strings.TrimSpace(line)
		if !strings.HasPrefix(line, "include") {
			continue
		}
		for _, m := range gradleProject.FindAllStringSubmatch(line, -1) {
			out = append(out, strings.ReplaceAll(strings.Trim(m[1], ":"), ":", "/"))
		}
	}
	return out
}

// expandModules turns the patterns into existing folders, relative to dir.
func expandModules(dir string, patterns []string) []string {
	seen := map[string]bool{}
	excluded := map[string]bool{}
	for _, p := range patterns {
		if rest, ok := strings.CutPrefix(strings.TrimSpace(p), "!"); ok {
			excluded[filepath.ToSlash(filepath.Clean(strings.TrimPrefix(rest, "./")))] = true
		}
	}
	var out []string
	add := func(rel string) {
		rel = filepath.ToSlash(filepath.Clean(rel))
		if rel == "." || seen[rel] || excluded[rel] || strings.HasPrefix(rel, "../") || rel == ".." || filepath.IsAbs(rel) {
			return
		}
		if info, err := os.Stat(filepath.Join(dir, filepath.FromSlash(rel))); err != nil || !info.IsDir() {
			return
		}
		seen[rel] = true
		out = append(out, rel)
	}
	for _, p := range patterns {
		p = strings.TrimSpace(strings.TrimPrefix(filepath.ToSlash(p), "./"))
		if p == "" || strings.HasPrefix(p, "!") {
			continue
		}
		p = strings.TrimSuffix(strings.TrimSuffix(p, "/**"), "/")
		if !strings.ContainsAny(p, "*?[") {
			add(p)
			continue
		}
		matches, err := filepath.Glob(filepath.Join(dir, filepath.FromSlash(p)))
		if err != nil {
			continue
		}
		for _, m := range matches {
			if rel, err := filepath.Rel(dir, m); err == nil {
				add(rel)
			}
		}
		if len(out) >= maxModules {
			break
		}
	}
	slices.Sort(out)
	if len(out) > maxModules {
		out = out[:maxModules]
	}
	return out
}
