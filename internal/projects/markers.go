package projects

import (
	"encoding/json"
	"path"
	"slices"
	"strings"
)

// Strength tells whether a marker file alone makes a folder a project.
type Strength int

// Marker strengths. A language manifest is strong; a Makefile or a
// Dockerfile alone is weak: many folders that are not projects have one.
const (
	Weak Strength = iota
	Strong
)

// Marker maps a file name (or a "*.ext" pattern) to a technology.
type Marker struct {
	Pattern    string // lower-case file name, or "*.ext"
	Technology string
	Strength   Strength
}

// Markers is the table of files that reveal a project and its technologies.
var Markers = []Marker{
	// JavaScript and TypeScript.
	{"package.json", "node", Strong},
	{"deno.json", "deno", Strong},
	{"deno.jsonc", "deno", Strong},
	{"tsconfig.json", "typescript", Weak},
	{"pnpm-lock.yaml", "pnpm", Weak},
	{"yarn.lock", "yarn", Weak},
	{"package-lock.json", "npm", Weak},
	{"bun.lockb", "bun", Weak},
	{"bun.lock", "bun", Weak},
	// Go, Rust, Python.
	{"go.mod", "go", Strong},
	{"go.work", "go", Strong},
	{"cargo.toml", "rust", Strong},
	{"pyproject.toml", "python", Strong},
	{"requirements.txt", "python", Strong},
	{"setup.py", "python", Strong},
	{"pipfile", "python", Strong},
	{"uv.lock", "uv", Weak},
	{"poetry.lock", "poetry", Weak},
	// JVM.
	{"pom.xml", "java", Strong},
	{"build.gradle", "gradle", Strong},
	{"build.gradle.kts", "kotlin", Strong},
	{"settings.gradle", "gradle", Strong},
	{"settings.gradle.kts", "kotlin", Strong},
	// .NET.
	{"*.sln", "dotnet", Strong},
	{"*.csproj", "csharp", Strong},
	{"*.fsproj", "fsharp", Strong},
	{"*.vbproj", "vbnet", Strong},
	{"global.json", "dotnet", Weak},
	// Other languages.
	{"composer.json", "php", Strong},
	{"gemfile", "ruby", Strong},
	{"pubspec.yaml", "dart", Strong},
	{"package.swift", "swift", Strong},
	{"mix.exs", "elixir", Strong},
	{"cmakelists.txt", "cmake", Strong},
	{"meson.build", "meson", Strong},
	{"makefile", "make", Weak},
	// Containers and infrastructure.
	{"dockerfile", "docker", Weak},
	{"docker-compose.yml", "docker", Weak},
	{"docker-compose.yaml", "docker", Weak},
	{"compose.yaml", "docker", Weak},
	{"compose.yml", "docker", Weak},
	{"*.tf", "terraform", Weak},
	// Desktop frameworks with their own file.
	{"wails.json", "wails", Weak},
	{"tauri.conf.json", "tauri", Weak},
}

// Detection is a technology found in a folder.
type Detection struct {
	Technology string
	File       string // the marker file name, as found on disk
	Strength   Strength
}

var exactMarkers, extMarkers = func() (map[string]Marker, map[string]Marker) {
	exact, ext := map[string]Marker{}, map[string]Marker{}
	for _, m := range Markers {
		if e, ok := strings.CutPrefix(m.Pattern, "*"); ok {
			ext[e] = m
		} else {
			exact[m.Pattern] = m
		}
	}
	return exact, ext
}()

// MatchMarker returns the marker matching a file name, if any.
func MatchMarker(name string) (Marker, bool) {
	lower := strings.ToLower(name)
	if m, ok := exactMarkers[lower]; ok {
		return m, true
	}
	if e := path.Ext(lower); e != "" {
		if m, ok := extMarkers[e]; ok {
			return m, true
		}
	}
	return Marker{}, false
}

// Detect returns the technologies revealed by the file names of a folder,
// one per technology (the first file found wins), sorted by technology.
func Detect(fileNames []string) []Detection {
	var out []Detection
	for _, name := range fileNames {
		m, ok := MatchMarker(name)
		if !ok {
			continue
		}
		i := slices.IndexFunc(out, func(d Detection) bool { return d.Technology == m.Technology })
		switch {
		case i < 0:
			out = append(out, Detection{m.Technology, name, m.Strength})
		case m.Strength > out[i].Strength:
			out[i] = Detection{m.Technology, name, m.Strength}
		}
	}
	slices.SortFunc(out, func(a, b Detection) int { return strings.Compare(a.Technology, b.Technology) })
	return out
}

// IsProject reports whether the detections make the folder a project: at
// least one strong marker.
func IsProject(detections []Detection) bool {
	return slices.ContainsFunc(detections, func(d Detection) bool { return d.Strength == Strong })
}

// MaxManifestSize bounds the package.json files read for frameworks.
const MaxManifestSize = 1 << 20

// frameworkPackages maps an npm dependency to the framework it reveals.
var frameworkPackages = map[string]string{
	"react":            "react",
	"vue":              "vue",
	"svelte":           "svelte",
	"@sveltejs/kit":    "sveltekit",
	"@angular/core":    "angular",
	"next":             "nextjs",
	"nuxt":             "nuxt",
	"vite":             "vite",
	"electron":         "electron",
	"@tauri-apps/api":  "tauri",
	"@tauri-apps/cli":  "tauri",
	"@wailsio/runtime": "wails",
	"astro":            "astro",
	"@remix-run/react": "remix",
	"solid-js":         "solid",
	"express":          "express",
	"@nestjs/core":     "nestjs",
}

// FrameworksFromPackageJSON returns the frameworks used by a package.json,
// sorted. Invalid or oversized content returns nothing.
func FrameworksFromPackageJSON(data []byte) []string {
	if len(data) > MaxManifestSize {
		return nil
	}
	var manifest struct {
		Dependencies    map[string]json.RawMessage `json:"dependencies"`
		DevDependencies map[string]json.RawMessage `json:"devDependencies"`
	}
	if err := json.Unmarshal(data, &manifest); err != nil {
		return nil
	}
	var out []string
	for _, deps := range []map[string]json.RawMessage{manifest.Dependencies, manifest.DevDependencies} {
		for dep := range deps {
			if fw, ok := frameworkPackages[dep]; ok && !slices.Contains(out, fw) {
				out = append(out, fw)
			}
		}
	}
	slices.Sort(out)
	return out
}
