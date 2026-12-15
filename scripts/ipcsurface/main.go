// Command ipcsurface writes the list of methods bound to the frontend into
// docs/SECURITY.md, between the "ipc-surface" markers. With -check it fails
// if the file is out of date instead of writing it (used in CI).
//
// Usage: go run ./scripts/ipcsurface [-check]
package main

import (
	"bytes"
	"flag"
	"fmt"
	"log"
	"os"
	"reflect"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/app"
)

const (
	file        = "docs/SECURITY.md"
	beginMarker = "<!-- ipc-surface:begin -->"
	endMarker   = "<!-- ipc-surface:end -->"
)

func main() {
	check := flag.Bool("check", false, "fail if docs/SECURITY.md is out of date")
	flag.Parse()
	log.SetFlags(0)

	content, err := os.ReadFile(file)
	if err != nil {
		log.Fatal(err)
	}
	updated, err := replaceSection(content, Render(app.BoundServiceTypes()))
	if err != nil {
		log.Fatal(err)
	}
	if bytes.Equal(content, updated) {
		fmt.Println("IPC surface up to date")
		return
	}
	if *check {
		log.Fatalf("%s is out of date: run `task generate`", file)
	}
	if err := os.WriteFile(file, updated, 0o600); err != nil { //nolint:gosec // constant path
		log.Fatal(err)
	}
	fmt.Println("IPC surface updated")
}

// Render returns a Markdown table of every exported method of the services.
func Render(services []reflect.Type) string {
	var b strings.Builder
	b.WriteString("| Service | Méthode | Paramètres | Retour |\n|---|---|---|---|\n")
	for _, svc := range services {
		name := svc.Elem().Name()
		for i := range svc.NumMethod() {
			m := svc.Method(i)
			fmt.Fprintf(&b, "| `%s` | `%s` | %s | %s |\n", name, m.Name, types(m.Type, 1, m.Type.NumIn(), true), types(m.Type, 0, m.Type.NumOut(), false))
		}
	}
	return b.String()
}

func types(fn reflect.Type, from, to int, in bool) string {
	var parts []string
	for i := from; i < to; i++ {
		var t reflect.Type
		if in {
			t = fn.In(i)
		} else {
			t = fn.Out(i)
		}
		parts = append(parts, "`"+t.String()+"`")
	}
	if len(parts) == 0 {
		return "—"
	}
	return strings.Join(parts, ", ")
}

func replaceSection(content []byte, section string) ([]byte, error) {
	text := strings.ReplaceAll(string(content), "\r\n", "\n")
	start := strings.Index(text, beginMarker)
	end := strings.Index(text, endMarker)
	if start < 0 || end < start {
		return nil, fmt.Errorf("%s: markers %q and %q not found", file, beginMarker, endMarker)
	}
	return []byte(text[:start+len(beginMarker)] + "\n" + section + text[end:]), nil
}
