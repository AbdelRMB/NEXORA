package projects

import (
	"slices"
	"testing"
)

func TestDetect(t *testing.T) {
	got := Detect([]string{"README.md", "Package.json", "pnpm-lock.yaml", "tsconfig.json", "App.csproj", "main.tf", "Makefile"})
	var techs []string
	for _, d := range got {
		techs = append(techs, d.Technology)
	}
	want := []string{"csharp", "make", "node", "pnpm", "terraform", "typescript"}
	if !slices.Equal(techs, want) {
		t.Fatalf("technologies = %v, want %v", techs, want)
	}
	if got[2].File != "Package.json" || got[2].Strength != Strong {
		t.Errorf("node detection = %+v", got[2])
	}
	if !IsProject(got) {
		t.Error("strong markers not recognised")
	}
}

func TestWeakMarkersAloneAreNotAProject(t *testing.T) {
	for _, files := range [][]string{
		{"Makefile"},
		{"Dockerfile", "docker-compose.yml"},
		{"tsconfig.json"},
		{"notes.txt"},
		nil,
	} {
		if IsProject(Detect(files)) {
			t.Errorf("%v detected as a project", files)
		}
	}
}

func TestStrongMarkerWinsForSameTechnology(t *testing.T) {
	// settings.gradle (strong) and build.gradle (strong) are both "gradle";
	// global.json (weak) and App.sln (strong) are both "dotnet".
	got := Detect([]string{"global.json", "App.sln"})
	if len(got) != 1 || got[0].File != "App.sln" || got[0].Strength != Strong {
		t.Errorf("got %+v", got)
	}
}

func TestFrameworksFromPackageJSON(t *testing.T) {
	data := []byte(`{"dependencies":{"react":"^19","next":"15"},"devDependencies":{"vite":"6","typescript":"5","react":"x"}}`)
	if got := FrameworksFromPackageJSON(data); !slices.Equal(got, []string{"nextjs", "react", "vite"}) {
		t.Errorf("frameworks = %v", got)
	}
	if got := FrameworksFromPackageJSON([]byte("{not json")); got != nil {
		t.Errorf("invalid JSON gave %v", got)
	}
	big := make([]byte, MaxManifestSize+1)
	if got := FrameworksFromPackageJSON(big); got != nil {
		t.Errorf("oversized manifest gave %v", got)
	}
}
