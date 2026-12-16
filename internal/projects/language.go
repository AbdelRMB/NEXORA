package projects

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
)

// extensionLanguages maps file extensions (lower case) to languages.
var extensionLanguages = map[string]string{
	".go": "go", ".rs": "rust", ".py": "python", ".pyw": "python",
	".ts": "typescript", ".tsx": "typescript", ".mts": "typescript", ".cts": "typescript",
	".js": "javascript", ".jsx": "javascript", ".mjs": "javascript", ".cjs": "javascript",
	".java": "java", ".kt": "kotlin", ".kts": "kotlin", ".scala": "scala", ".groovy": "groovy",
	".cs": "csharp", ".fs": "fsharp", ".vb": "vbnet",
	".c": "c", ".h": "c", ".cpp": "cpp", ".cc": "cpp", ".cxx": "cpp", ".hpp": "cpp", ".hh": "cpp",
	".php": "php", ".rb": "ruby", ".swift": "swift", ".m": "objectivec", ".dart": "dart",
	".ex": "elixir", ".exs": "elixir", ".erl": "erlang", ".hs": "haskell", ".lua": "lua",
	".zig": "zig", ".nim": "nim", ".jl": "julia", ".r": "r", ".clj": "clojure",
	".vue": "vue", ".svelte": "svelte", ".sh": "shell", ".bash": "shell", ".ps1": "powershell",
	".sql": "sql",
}

// markerLanguages gives the language a marker technology stands for.
var markerLanguages = map[string]string{
	"node": "javascript", "deno": "typescript", "typescript": "typescript", "go": "go", "rust": "rust",
	"python": "python", "java": "java", "kotlin": "kotlin", "csharp": "csharp", "fsharp": "fsharp",
	"vbnet": "vbnet", "php": "php", "ruby": "ruby", "dart": "dart", "swift": "swift", "elixir": "elixir",
}

// skippedDirs are never sampled: dependencies, build output, tools.
var skippedDirs = map[string]bool{
	"node_modules": true, "vendor": true, "dist": true, "build": true, "target": true, "out": true,
	"bin": true, "obj": true, "__pycache__": true, "venv": true, "Pods": true, "DerivedData": true,
	"coverage": true,
}

// SampleLimits bound the files read to guess the language.
type SampleLimits struct {
	MaxFiles int // default 5,000
	MaxDepth int // default 6
}

// LanguageSample is the result of SampleLanguage.
type LanguageSample struct {
	Language string         // "" when no source file was seen
	Files    int            // files whose name was read
	Counts   map[string]int // source files per language
	// Modified is the latest modification time among the sampled files
	// (Unix milliseconds, 0 when unknown).
	Modified int64
}

// SampleLanguage guesses the main language of the project at dir from the
// extensions of a bounded sample of its files (names only: no file is
// opened, so cloud placeholders are never downloaded), weighted by the
// marker technologies. Hidden folders, dependency and build folders, and
// the folders and patterns of the root .gitignore are skipped.
func SampleLanguage(dir string, technologies []string, limits SampleLimits) LanguageSample {
	if limits.MaxFiles <= 0 {
		limits.MaxFiles = 5000
	}
	if limits.MaxDepth <= 0 {
		limits.MaxDepth = 6
	}
	ignore := readGitignore(dir)
	res := LanguageSample{Counts: map[string]int{}}
	type item struct {
		path  string
		depth int
	}
	queue := []item{{dir, 0}}
	for len(queue) > 0 && res.Files < limits.MaxFiles {
		it := queue[0]
		queue = queue[1:]
		entries, err := os.ReadDir(it.path)
		if err != nil {
			continue
		}
		for _, e := range entries {
			name := e.Name()
			rel, _ := filepath.Rel(dir, filepath.Join(it.path, name))
			if ignore.match(filepath.ToSlash(rel), e.IsDir()) {
				continue
			}
			if e.IsDir() {
				if strings.HasPrefix(name, ".") || skippedDirs[name] || it.depth+1 > limits.MaxDepth {
					continue
				}
				queue = append(queue, item{filepath.Join(it.path, name), it.depth + 1})
				continue
			}
			if !e.Type().IsRegular() {
				continue
			}
			res.Files++
			// Read from the folder listing: no file is opened.
			if info, err := e.Info(); err == nil {
				res.Modified = max(res.Modified, info.ModTime().UnixMilli())
			}
			if lang, ok := extensionLanguages[strings.ToLower(filepath.Ext(name))]; ok {
				res.Counts[lang]++
			}
			if res.Files >= limits.MaxFiles {
				break
			}
		}
	}
	res.Language = pickLanguage(res.Counts, technologies)
	return res
}

// pickLanguage weighs the counts with the markers: a marker is worth a
// tenth of the source files seen (10 at least), so a Go module with a few
// scripts stays a Go project.
func pickLanguage(counts map[string]int, technologies []string) string {
	total := 0
	for _, n := range counts {
		total += n
	}
	if total == 0 {
		return ""
	}
	scores := map[string]int{}
	for lang, n := range counts {
		scores[lang] = n
	}
	bonus := max(10, total/10)
	for _, tech := range technologies {
		if lang, ok := markerLanguages[tech]; ok && counts[lang] > 0 {
			scores[lang] += bonus
		}
	}
	best, bestScore := "", -1
	langs := make([]string, 0, len(scores))
	for lang := range scores {
		langs = append(langs, lang)
	}
	slices.Sort(langs) // ties: stable, by name
	for _, lang := range langs {
		if scores[lang] > bestScore {
			best, bestScore = lang, scores[lang]
		}
	}
	return best
}

// gitignore holds the simple patterns of a .gitignore: names and globs
// matched against each path component, or anchored paths ("/build").
// Negations and patterns with "**" in the middle are not supported: the
// sample only needs to skip the big generated folders.
type gitignore struct {
	names    []string // "*.log", "tmp"
	anchored []string // "build", "src/gen" (from "/build", "src/gen/")
	dirsOnly map[string]bool
}

func readGitignore(dir string) gitignore {
	g := gitignore{dirsOnly: map[string]bool{}}
	data, err := os.ReadFile(filepath.Join(dir, ".gitignore")) //nolint:gosec // file of a known project, read for its patterns only
	if err != nil || len(data) > 1<<20 {
		return g
	}
	for _, line := range strings.Split(string(data), "\n") {
		p := strings.TrimSpace(line)
		if p == "" || strings.HasPrefix(p, "#") || strings.HasPrefix(p, "!") {
			continue
		}
		dirOnly := strings.HasSuffix(p, "/")
		p = strings.Trim(p, "/")
		p = strings.TrimPrefix(p, "**/")
		if p == "" || strings.Contains(p, "**") {
			continue
		}
		if dirOnly {
			g.dirsOnly[p] = true
		}
		if strings.Contains(p, "/") || strings.HasPrefix(strings.TrimSpace(line), "/") {
			g.anchored = append(g.anchored, p)
		} else {
			g.names = append(g.names, p)
		}
	}
	return g
}

func (g gitignore) match(rel string, isDir bool) bool {
	base := rel[strings.LastIndex(rel, "/")+1:]
	for _, p := range g.names {
		if g.dirsOnly[p] && !isDir {
			continue
		}
		if ok, _ := filepath.Match(p, base); ok {
			return true
		}
	}
	for _, p := range g.anchored {
		if g.dirsOnly[p] && !isDir {
			continue
		}
		if ok, _ := filepath.Match(p, rel); ok {
			return true
		}
	}
	return false
}
