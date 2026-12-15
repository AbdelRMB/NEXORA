// Command checklayers verifies that every package under internal/ only
// imports the internal packages listed in the "Allowed internal
// dependencies:" line of its doc.go.
//
// Usage: go run ./scripts/checklayers
package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

func main() {
	log.SetFlags(0)
	module, err := goOutput("list", "-m")
	if err != nil {
		log.Fatal(err)
	}
	module = strings.TrimSpace(module)

	entries, err := os.ReadDir("internal")
	if err != nil {
		log.Fatal(err)
	}
	rules := map[string]Rule{}
	for _, entry := range entries {
		if !entry.IsDir() {
			continue
		}
		doc, err := os.ReadFile(filepath.Join("internal", entry.Name(), "doc.go")) //nolint:gosec // fixed tree
		if err != nil {
			log.Fatalf("internal/%s: %v", entry.Name(), err)
		}
		rule, err := ParseRule(string(doc))
		if err != nil {
			log.Fatalf("internal/%s/doc.go: %v", entry.Name(), err)
		}
		rules[entry.Name()] = rule
	}

	out, err := goOutput("list", "-json=ImportPath,Imports", "./internal/...")
	if err != nil {
		log.Fatal(err)
	}
	var pkgs []Package
	decoder := json.NewDecoder(strings.NewReader(out))
	for {
		var pkg Package
		if err := decoder.Decode(&pkg); errors.Is(err, io.EOF) {
			break
		} else if err != nil {
			log.Fatal(err)
		}
		pkgs = append(pkgs, pkg)
	}

	violations, err := Check(module, pkgs, rules)
	if err != nil {
		log.Fatal(err)
	}
	for _, v := range violations {
		fmt.Println(v)
	}
	if len(violations) > 0 {
		os.Exit(1)
	}
	fmt.Printf("layers OK (%d packages)\n", len(pkgs))
}

func goOutput(args ...string) (string, error) {
	var stdout, stderr bytes.Buffer
	cmd := exec.Command("go", args...) //nolint:gosec // fixed "go" binary, arguments built in this file
	cmd.Stdout, cmd.Stderr = &stdout, &stderr
	if err := cmd.Run(); err != nil {
		return "", fmt.Errorf("go %s: %w\n%s", strings.Join(args, " "), err, stderr.String())
	}
	return stdout.String(), nil
}
