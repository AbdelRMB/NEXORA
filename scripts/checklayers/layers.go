package main

import (
	"fmt"
	"regexp"
	"slices"
	"sort"
	"strings"
)

// Rule lists the internal top-level packages a package may import.
type Rule struct {
	All     bool     // "every package except cmd."
	Allowed []string // top-level package names
}

// Package is the subset of `go list -json` output used by the check.
type Package struct {
	ImportPath string
	Imports    []string
}

// Violation is an import that breaks the layer rules.
type Violation struct {
	From, To string
}

func (v Violation) String() string {
	return fmt.Sprintf("%s must not import %s", v.From, v.To)
}

var allowedLine = regexp.MustCompile(`(?m)^// Allowed internal dependencies: (.+)$`)

// ParseRule reads the "Allowed internal dependencies:" line of a doc.go.
func ParseRule(doc string) (Rule, error) {
	match := allowedLine.FindStringSubmatch(doc)
	if match == nil {
		return Rule{}, fmt.Errorf(`missing "// Allowed internal dependencies:" line`)
	}
	value := strings.TrimSuffix(strings.TrimSpace(match[1]), ".")
	switch value {
	case "none":
		return Rule{}, nil
	case "every package except cmd":
		return Rule{All: true}, nil
	}
	var rule Rule
	for _, name := range strings.Split(value, ",") {
		if name = strings.TrimSpace(name); name != "" {
			rule.Allowed = append(rule.Allowed, name)
		}
	}
	return rule, nil
}

// topLevel returns the top-level internal package of an import path
// ("<module>/internal/app/dto" -> "app"), or "" outside internal/.
func topLevel(module, importPath string) string {
	rest, ok := strings.CutPrefix(importPath, module+"/internal/")
	if !ok {
		return ""
	}
	name, _, _ := strings.Cut(rest, "/")
	return name
}

// Check returns every import that is not allowed by the rules.
func Check(module string, pkgs []Package, rules map[string]Rule) ([]Violation, error) {
	var violations []Violation
	for _, pkg := range pkgs {
		from := topLevel(module, pkg.ImportPath)
		if from == "" {
			continue
		}
		rule, ok := rules[from]
		if !ok {
			return nil, fmt.Errorf("no rule for internal/%s (add a doc.go)", from)
		}
		for _, imp := range pkg.Imports {
			if strings.HasPrefix(imp, module+"/cmd/") {
				violations = append(violations, Violation{pkg.ImportPath, imp})
				continue
			}
			to := topLevel(module, imp)
			if to == "" || to == from || rule.All || slices.Contains(rule.Allowed, to) {
				continue
			}
			violations = append(violations, Violation{pkg.ImportPath, imp})
		}
	}
	sort.Slice(violations, func(i, j int) bool { return violations[i].String() < violations[j].String() })
	return violations, nil
}
