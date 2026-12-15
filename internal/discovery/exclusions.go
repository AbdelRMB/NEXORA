package discovery

import (
	"path/filepath"
	"runtime"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
)

// RuleKind is how an exclusion matches a folder.
type RuleKind string

// Rule kinds.
const (
	RulePath   RuleKind = "path"   // this exact folder (and everything below)
	RuleName   RuleKind = "name"   // any folder with this name, at any level
	RuleSuffix RuleKind = "suffix" // any folder whose path ends with these components
	// RuleBuildOutput is a folder name skipped only inside a project:
	// "build" or "dist" next to a manifest is output, elsewhere it may be a
	// repository named "build".
	RuleBuildOutput RuleKind = "buildOutput"
)

// RuleSource tells where an exclusion comes from.
type RuleSource string

// Rule sources.
const (
	SourceSystem  RuleSource = "system"  // operating system folders
	SourceDefault RuleSource = "default" // caches and dependency folders
	SourceUser    RuleSource = "user"    // added by the user
)

// Rule is one exclusion.
type Rule struct {
	Kind    RuleKind   `json:"kind"`
	Pattern string     `json:"pattern"`
	Source  RuleSource `json:"source"`
}

// IgnoreFile is the name of the file that excludes its folder from scans.
const IgnoreFile = ".nexora-ignore"

// Dependency and tool folders skipped at any level (DISC-021).
var defaultNames = []string{
	"node_modules", "bower_components", "jspm_packages", ".pnpm-store",
	".venv", "venv", "__pycache__", ".tox", ".mypy_cache", ".pytest_cache", ".ruff_cache",
	".gradle", ".idea", ".vs", ".terraform", ".rustup", ".npm", ".yarn-cache",
}

// Build output folders, skipped inside a project only.
var buildOutputNames = []string{
	"target", "dist", "build", "out", ".next", ".nuxt", ".svelte-kit", ".output",
	".angular", ".turbo", "Pods", "DerivedData", "obj", "bin",
}

// Cache and tool folders recognised by the end of their path, in any user
// profile (written with "/", converted to the platform separator).
var defaultSuffixes = []string{
	"AppData/Local/Temp", "AppData/Local/Packages", "AppData/Local/Microsoft", "AppData/Roaming/Microsoft",
	"AppData/Local/Programs", "AppData/Roaming/Code", "AppData/Local/Google/Chrome",
	"AppData/Local/BraveSoftware", "AppData/Local/Mozilla", "AppData/Roaming/Mozilla",
	"AppData/Roaming/Opera Software", "AppData/Local/npm-cache", "AppData/Roaming/npm-cache",
	"AppData/Local/pnpm", "AppData/Local/Yarn", "AppData/Local/pip", "AppData/Local/NuGet",
	"AppData/Local/JetBrains", "AppData/Local/Docker",
	"go/pkg/mod", ".cargo/registry", ".cargo/git", ".m2/repository", ".nuget/packages",
	".cache", ".vscode/extensions", ".vscode-server", ".cursor/extensions",
	"Library/Caches", "Library/Containers", "Library/Developer/Xcode/DerivedData",
}

// Folders at the root of every Windows volume.
var windowsVolumeFolders = []string{
	"$Recycle.Bin", "System Volume Information", "Recovery", "PerfLogs", "$WinREAgent",
	"Config.Msi", "MSOCache", "Windows.old", "$SysReset", "$Windows.~BT", "$Windows.~WS",
}

// Environment is what the default exclusions depend on.
type Environment struct {
	GOOS        string
	Getenv      func(string) string
	VolumeRoots []string // mount points of the known volumes
	AppDirs     []string // folders of NEXORA itself
}

// DefaultRules returns the built-in exclusions for env.
func DefaultRules(env Environment) []Rule {
	var rules []Rule
	add := func(kind RuleKind, source RuleSource, patterns ...string) {
		for _, p := range patterns {
			if p != "" {
				rules = append(rules, Rule{Kind: kind, Pattern: p, Source: source})
			}
		}
	}
	if env.GOOS == "windows" {
		for _, v := range []string{"SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"} {
			add(RulePath, SourceSystem, env.Getenv(v))
		}
		for _, root := range env.VolumeRoots {
			for _, name := range windowsVolumeFolders {
				add(RulePath, SourceSystem, filepath.Join(root, name))
			}
		}
	} else {
		add(RulePath, SourceSystem, "/proc", "/sys", "/dev", "/run", "/snap", "/var/lib/docker",
			"/var/lib/containers", "/System", "/Library/Caches", "/private/var", "/Volumes/Recovery")
	}
	add(RulePath, SourceDefault, env.AppDirs...)
	add(RuleName, SourceDefault, defaultNames...)
	add(RuleBuildOutput, SourceDefault, buildOutputNames...)
	add(RuleSuffix, SourceDefault, defaultSuffixes...)
	return rules
}

// Matcher decides which folders are skipped. Names are matched through
// hash tables; it is safe for concurrent use once built.
type Matcher struct {
	foldCase     bool
	names        map[string]Rule
	buildOutputs map[string]Rule
	paths        map[string]Rule
	suffixes     []suffixRule
}

type suffixRule struct {
	tail string // separator + lower-case components
	rule Rule
}

// NewMatcher compiles rules. Glob rules are not supported yet and are
// ignored.
func NewMatcher(rules []Rule) *Matcher {
	m := &Matcher{
		foldCase:     runtime.GOOS == "windows" || runtime.GOOS == "darwin",
		names:        map[string]Rule{},
		buildOutputs: map[string]Rule{},
		paths:        map[string]Rule{},
	}
	for _, r := range rules {
		switch r.Kind {
		case RuleName:
			m.names[m.fold(r.Pattern)] = r
		case RuleBuildOutput:
			m.buildOutputs[m.fold(r.Pattern)] = r
		case RulePath:
			if clean, err := pathguard.Clean(r.Pattern); err == nil {
				m.paths[pathguard.Key(clean)] = r
			}
		case RuleSuffix:
			tail := string(filepath.Separator) + filepath.FromSlash(strings.Trim(r.Pattern, `/\`))
			m.suffixes = append(m.suffixes, suffixRule{tail: m.fold(tail), rule: r})
		}
	}
	return m
}

// fold lower-cases names where the file system ignores case.
func (m *Matcher) fold(s string) string {
	if m.foldCase {
		return strings.ToLower(s)
	}
	return s
}

// MatchDir reports whether the folder path (named name) is skipped.
// inProject is true when its parent is a project, which also skips build
// output folders.
func (m *Matcher) MatchDir(path, name string, inProject bool) (Rule, bool) {
	folded := m.fold(name)
	if r, ok := m.names[folded]; ok {
		return r, true
	}
	if inProject {
		if r, ok := m.buildOutputs[folded]; ok {
			return r, true
		}
	}
	if len(m.paths) > 0 {
		if r, ok := m.paths[pathguard.Key(path)]; ok {
			return r, true
		}
	}
	if len(m.suffixes) > 0 {
		key := m.fold(path)
		for _, s := range m.suffixes {
			if strings.HasSuffix(key, s.tail) {
				return s.rule, true
			}
		}
	}
	return Rule{}, false
}

// Explain reports whether path, or one of its parents, is excluded, and
// by which rule. Build output folders are not considered: they depend on
// the content of the parent folder.
func (m *Matcher) Explain(path string) (Rule, bool) {
	for p := path; ; {
		if r, ok := m.MatchDir(p, filepath.Base(p), false); ok {
			return r, true
		}
		parent := filepath.Dir(p)
		if parent == p {
			return Rule{}, false
		}
		p = parent
	}
}
