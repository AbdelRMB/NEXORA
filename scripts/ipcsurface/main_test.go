package main

import (
	"reflect"
	"strings"
	"testing"
)

type fakeService struct{}

func (*fakeService) Hello(string, int) (string, error) { return "", nil }

func TestRender(t *testing.T) {
	t.Parallel()

	got := Render([]reflect.Type{reflect.TypeFor[*fakeService]()})
	want := "| `fakeService` | `Hello` | `string`, `int` | `string`, `error` |"
	if !strings.Contains(got, want) {
		t.Fatalf("Render() = %q, want a line %q", got, want)
	}
}

func TestReplaceSection(t *testing.T) {
	t.Parallel()

	in := "a\n" + beginMarker + "\nold\n" + endMarker + "\nb\n"
	out, err := replaceSection([]byte(in), "new\n")
	if err != nil {
		t.Fatal(err)
	}
	if want := "a\n" + beginMarker + "\nnew\n" + endMarker + "\nb\n"; string(out) != want {
		t.Fatalf("got %q, want %q", out, want)
	}
	if _, err := replaceSection([]byte("no markers"), "x"); err == nil {
		t.Fatal("expected an error without markers")
	}
}
