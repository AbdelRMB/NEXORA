package projects

import (
	"slices"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/testutil/fstree"
)

func TestDetectWorkspace(t *testing.T) {
	cases := []struct {
		name  string
		files map[string]string
		dirs  []string
		want  Workspace
	}{
		{
			name:  "pnpm",
			files: map[string]string{"pnpm-workspace.yaml": "packages:\n  - 'apps/*'\n  - \"packages/ui\" # shared\n  - '!apps/old'\ncatalog:\n  - x\n"},
			dirs:  []string{"apps/web", "apps/admin", "apps/old", "packages/ui", "packages/other"},
			want:  Workspace{Kind: "pnpm", Modules: []string{"apps/admin", "apps/web", "packages/ui"}},
		},
		{
			name:  "npm list and object",
			files: map[string]string{"package.json": `{"workspaces":{"packages":["libs/*"]}}`},
			dirs:  []string{"libs/a", "libs/b"},
			want:  Workspace{Kind: "npm", Modules: []string{"libs/a", "libs/b"}},
		},
		{
			name:  "go.work",
			files: map[string]string{"go.work": "go 1.27\n\nuse (\n\t./api // the API\n\t./cli\n)\nuse ./tools\n"},
			dirs:  []string{"api", "cli", "tools"},
			want:  Workspace{Kind: "go", Modules: []string{"api", "cli", "tools"}},
		},
		{
			name:  "cargo",
			files: map[string]string{"Cargo.toml": "[workspace]\nmembers = [\n  \"crates/*\",\n  \"xtask\",\n]\n\n[profile.release]\nlto = true\n"},
			dirs:  []string{"crates/core", "crates/cli", "xtask"},
			want:  Workspace{Kind: "cargo", Modules: []string{"crates/cli", "crates/core", "xtask"}},
		},
		{
			name:  "gradle",
			files: map[string]string{"settings.gradle.kts": "rootProject.name = \"x\"\ninclude(\":app\", \":libs:net\")\ninclude 'missing'\n"},
			dirs:  []string{"app", "libs/net"},
			want:  Workspace{Kind: "gradle", Modules: []string{"app", "libs/net"}},
		},
		{
			name:  "paths leaving the project are ignored",
			files: map[string]string{"go.work": "use ../outside\nuse ./in\n"},
			dirs:  []string{"in"},
			want:  Workspace{Kind: "go", Modules: []string{"in"}},
		},
		{
			name:  "no workspace",
			files: map[string]string{"package.json": `{"name":"single"}`},
			want:  Workspace{},
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			tr := fstree.New(t)
			for name, content := range tc.files {
				tr.File(name, content)
			}
			for _, d := range tc.dirs {
				tr.Dir(d)
			}
			tr.Dir("../outside")
			got := DetectWorkspace(tr.Root)
			if got.Kind != tc.want.Kind || !slices.Equal(got.Modules, tc.want.Modules) {
				t.Errorf("got %+v, want %+v", got, tc.want)
			}
		})
	}
}
