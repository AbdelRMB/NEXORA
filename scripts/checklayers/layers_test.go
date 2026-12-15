package main

import (
	"os"
	"path/filepath"
	"testing"
)

const module = "example.com/m"

func TestParseRule(t *testing.T) {
	t.Parallel()

	cases := map[string]Rule{
		"// Allowed internal dependencies: none.":                     {},
		"// Allowed internal dependencies: core, platform.":           {Allowed: []string{"core", "platform"}},
		"// Allowed internal dependencies: every package except cmd.": {All: true},
	}
	for doc, want := range cases {
		got, err := ParseRule(doc)
		if err != nil {
			t.Fatalf("%q: %v", doc, err)
		}
		if got.All != want.All || len(got.Allowed) != len(want.Allowed) {
			t.Errorf("%q: got %+v, want %+v", doc, got, want)
		}
	}
	if _, err := ParseRule("// Package x does things."); err == nil {
		t.Error("expected an error for a doc.go without rule")
	}
}

func TestCheckDetectsForbiddenImports(t *testing.T) {
	t.Parallel()

	rules := map[string]Rule{
		"core":     {},
		"platform": {Allowed: []string{"core"}},
		"git":      {Allowed: []string{"core", "platform"}},
		"app":      {All: true},
	}
	pkgs := []Package{
		{ImportPath: module + "/internal/core", Imports: []string{"fmt"}},
		{ImportPath: module + "/internal/platform", Imports: []string{module + "/internal/core"}},
		{ImportPath: module + "/internal/git", Imports: []string{module + "/internal/core", module + "/internal/app"}},
		{ImportPath: module + "/internal/app/dto", Imports: []string{module + "/internal/app"}},
		{ImportPath: module + "/internal/app", Imports: []string{module + "/internal/git", module + "/cmd/nexora"}},
		{ImportPath: module + "/internal/core", Imports: []string{module + "/internal/platform"}},
	}

	violations, err := Check(module, pkgs, rules)
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		module + "/internal/app must not import " + module + "/cmd/nexora",
		module + "/internal/core must not import " + module + "/internal/platform",
		module + "/internal/git must not import " + module + "/internal/app",
	}
	if len(violations) != len(want) {
		t.Fatalf("violations = %v, want %v", violations, want)
	}
	for i, v := range violations {
		if v.String() != want[i] {
			t.Errorf("violation %d = %q, want %q", i, v, want[i])
		}
	}
}

func TestCheckRequiresRule(t *testing.T) {
	t.Parallel()

	_, err := Check(module, []Package{{ImportPath: module + "/internal/unknown"}}, map[string]Rule{})
	if err == nil {
		t.Fatal("expected an error for a package without rule")
	}
}

// TestRepositoryDocFiles checks that every real doc.go declares a rule.
func TestRepositoryDocFiles(t *testing.T) {
	t.Parallel()

	entries, err := os.ReadDir(filepath.Join("..", "..", "internal"))
	if err != nil {
		t.Fatal(err)
	}
	for _, entry := range entries {
		if !entry.IsDir() {
			continue
		}
		doc, err := os.ReadFile(filepath.Join("..", "..", "internal", entry.Name(), "doc.go"))
		if err != nil {
			t.Errorf("internal/%s: %v", entry.Name(), err)
			continue
		}
		if _, err := ParseRule(string(doc)); err != nil {
			t.Errorf("internal/%s/doc.go: %v", entry.Name(), err)
		}
	}
}
