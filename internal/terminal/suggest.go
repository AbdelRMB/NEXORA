package terminal

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

// maxManifest bounds a manifest read for suggestions.
const maxManifest = 512 << 10

// Suggestion is a command found in a manifest. It is never run without a
// click and the approval of the user.
type Suggestion struct {
	Name    string
	Command string
	Dir     string // relative to the project, "" : the root
	Source  string // package.json, go.mod, Cargo.toml, compose, Taskfile.yml, Makefile
}

// subfolders where a front end or a back end often lives.
var subfolders = []string{"web", "frontend", "client", "app", "ui", "backend", "server", "api"}

// readManifest reads a small file of the project; nil when absent or too
// large. Links are not followed out of the project by the caller's paths.
func readManifest(dir, name string) []byte {
	f, err := os.Open(filepath.Join(dir, name)) //nolint:gosec // fixed names under the project folder
	if err != nil {
		return nil
	}
	defer f.Close() //nolint:errcheck // read-only
	data, err := io.ReadAll(io.LimitReader(f, maxManifest+1))
	if err != nil || len(data) > maxManifest {
		return nil
	}
	return data
}

func exists(dir, name string) bool {
	_, err := os.Stat(filepath.Join(dir, name))
	return err == nil
}

// packageManager picks npm, pnpm, yarn or bun from the lock file.
func packageManager(dir string) string {
	switch {
	case exists(dir, "pnpm-lock.yaml"):
		return "pnpm"
	case exists(dir, "yarn.lock"):
		return "yarn"
	case exists(dir, "bun.lockb") || exists(dir, "bun.lock"):
		return "bun"
	default:
		return "npm"
	}
}

// folders returns the root and the common subfolders that exist.
func folders(root string) []string {
	out := []string{""}
	for _, sub := range subfolders {
		if fi, err := os.Stat(filepath.Join(root, sub)); err == nil && fi.IsDir() {
			out = append(out, sub)
		}
	}
	return out
}

// SuggestCommands reads the manifests of a project (root and common
// subfolders) and proposes commands: package.json scripts with the right
// package manager, Go, Cargo, Docker Compose, Taskfile and Makefile.
func SuggestCommands(root string) []Suggestion {
	var out []Suggestion
	for _, rel := range folders(root) {
		dir := filepath.Join(root, rel)
		if data := readManifest(dir, "package.json"); data != nil {
			var pkg struct {
				Scripts map[string]string `json:"scripts"`
			}
			if json.Unmarshal(data, &pkg) == nil {
				pm := packageManager(dir)
				if pm == "npm" && rel != "" {
					pm = packageManager(root) // workspaces keep their lock at the root
				}
				names := make([]string, 0, len(pkg.Scripts))
				for name := range pkg.Scripts {
					if validScript(name) {
						names = append(names, name)
					}
				}
				slices.Sort(names)
				for _, name := range names {
					out = append(out, Suggestion{Name: name, Command: pm + " run " + name, Dir: rel, Source: "package.json"})
				}
			}
		}
		if exists(dir, "go.mod") {
			out = append(out,
				Suggestion{Name: "go run", Command: "go run .", Dir: rel, Source: "go.mod"},
				Suggestion{Name: "go test", Command: "go test ./...", Dir: rel, Source: "go.mod"})
		}
		if exists(dir, "Cargo.toml") {
			out = append(out,
				Suggestion{Name: "cargo run", Command: "cargo run", Dir: rel, Source: "Cargo.toml"},
				Suggestion{Name: "cargo test", Command: "cargo test", Dir: rel, Source: "Cargo.toml"})
		}
		for _, compose := range []string{"compose.yaml", "compose.yml", "docker-compose.yml", "docker-compose.yaml"} {
			if exists(dir, compose) {
				out = append(out, Suggestion{Name: "docker compose up", Command: "docker compose up", Dir: rel, Source: "compose"})
				break
			}
		}
		for _, name := range []string{"Taskfile.yml", "Taskfile.yaml"} {
			if data := readManifest(dir, name); data != nil {
				for _, task := range taskfileTasks(data) {
					out = append(out, Suggestion{Name: "task " + task, Command: "task " + task, Dir: rel, Source: "Taskfile.yml"})
				}
				break
			}
		}
		if data := readManifest(dir, "Makefile"); data != nil {
			for _, target := range makeTargets(data) {
				out = append(out, Suggestion{Name: "make " + target, Command: "make " + target, Dir: rel, Source: "Makefile"})
			}
		}
	}
	return out
}

// scriptName keeps the names a shell reads as one plain word.
var scriptName = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9:._-]{0,79}$`)

func validScript(name string) bool { return scriptName.MatchString(name) }

// taskfileTasks reads the names under "tasks:" (two-space indentation).
func taskfileTasks(data []byte) []string {
	var out []string
	inTasks := false
	sc := bufio.NewScanner(bytes.NewReader(data))
	for sc.Scan() {
		line := strings.TrimRight(sc.Text(), " \r")
		if line == "" || strings.HasPrefix(strings.TrimSpace(line), "#") {
			continue
		}
		if !strings.HasPrefix(line, " ") {
			inTasks = line == "tasks:"
			continue
		}
		if !inTasks || !strings.HasPrefix(line, "  ") || strings.HasPrefix(line, "   ") {
			continue
		}
		name, rest, ok := strings.Cut(strings.TrimSpace(line), ":")
		name = strings.Trim(name, `"'`)
		if ok && (rest == "" || strings.HasPrefix(rest, " ")) && validScript(name) && !strings.HasPrefix(name, "_") {
			out = append(out, name)
		}
	}
	return out
}

var makeTarget = regexp.MustCompile(`^([A-Za-z0-9][A-Za-z0-9_.-]*)\s*:([^=]|$)`)

// makeTargets reads the explicit targets of a Makefile.
func makeTargets(data []byte) []string {
	var out []string
	seen := map[string]bool{}
	sc := bufio.NewScanner(bytes.NewReader(data))
	for sc.Scan() {
		m := makeTarget.FindStringSubmatch(sc.Text())
		if m == nil || seen[m[1]] || strings.HasPrefix(m[1], ".") || strings.Contains(m[1], "%") {
			continue
		}
		seen[m[1]] = true
		out = append(out, m[1])
	}
	return out
}

// SuggestProfiles proposes profiles from the technologies found: a
// front end where a package.json is, a back end where go.mod or Cargo.toml
// is, and tests. They are suggestions: nothing is created or run.
func SuggestProfiles(root string) []Profile {
	var out []Profile
	add := func(name, kind, rel string) {
		mode := "project"
		if rel != "" {
			mode = "relative"
		}
		out = append(out, Profile{Name: name, Kind: kind, DirMode: mode, DirValue: rel, Env: map[string]string{}})
	}
	for _, rel := range folders(root) {
		dir := filepath.Join(root, rel)
		label := rel
		if label == "" {
			label = "."
		}
		if exists(dir, "package.json") {
			add("Frontend ("+label+")", "frontend", rel)
		}
		if exists(dir, "go.mod") || exists(dir, "Cargo.toml") || exists(dir, "pyproject.toml") {
			add("Backend ("+label+")", "backend", rel)
		}
	}
	if len(out) > 0 {
		add("Tests", "tests", "")
	}
	add("Git", "git", "")
	return out
}
