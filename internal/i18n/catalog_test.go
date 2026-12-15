package i18n

import (
	"os"
	"testing"
	"testing/fstest"
)

func testCatalog(t *testing.T) *Catalog {
	t.Helper()
	fsys := fstest.MapFS{
		"locales/en/native.json": {Data: []byte(`{"menu":{"quit":"Quit {app}","about":"About"}}`)},
		"locales/fr/native.json": {Data: []byte(`{"menu":{"quit":"Quitter {app}"}}`)},
	}
	c, err := Load(fsys, "locales")
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func TestTranslate(t *testing.T) {
	c := testCatalog(t)
	tests := []struct {
		language, key, want string
	}{
		{"fr", "native:menu.quit", "Quitter NEXORA"},
		{"en", "native:menu.quit", "Quit NEXORA"},
		{"fr", "native:menu.about", "About"},       // falls back to English
		{"de", "native:menu.quit", "Quit NEXORA"},  // unknown language
		{"fr", "native:missing", "native:missing"}, // unknown key
	}
	for _, tt := range tests {
		if got := c.T(tt.language, tt.key, map[string]string{"app": "NEXORA"}); got != tt.want {
			t.Errorf("T(%q, %q) = %q, want %q", tt.language, tt.key, got, tt.want)
		}
	}
	if got := c.T("en", "native:menu.quit", nil); got != "Quit {app}" {
		t.Errorf("missing parameter: got %q", got)
	}
}

func TestMatch(t *testing.T) {
	c := testCatalog(t)
	for tag, want := range map[string]string{"fr-FR": "fr", "fr_CA": "fr", "de-DE": "en", "": "en"} {
		if got := c.Match(tag); got != want {
			t.Errorf("Match(%q) = %q, want %q", tag, got, want)
		}
	}
	if got := c.Languages(); len(got) != 2 || got[0] != "en" || got[1] != "fr" {
		t.Errorf("Languages() = %v", got)
	}
}

func TestLoadErrors(t *testing.T) {
	cases := map[string]fstest.MapFS{
		"no source language": {"l/fr/a.json": {Data: []byte(`{}`)}},
		"invalid json":       {"l/en/a.json": {Data: []byte(`{`)}},
		"invalid value":      {"l/en/a.json": {Data: []byte(`{"a":1}`)}},
	}
	for name, fsys := range cases {
		if _, err := Load(fsys, "l"); err == nil {
			t.Errorf("%s: expected an error", name)
		}
	}
}

// The real translation files of the frontend must load.
func TestLoadFrontendLocales(t *testing.T) {
	c, err := Load(os.DirFS("../../frontend/src/locales"), ".")
	if err != nil {
		t.Fatal(err)
	}
	if got := c.T("fr", "common:errors.UNKNOWN", nil); got == "common:errors.UNKNOWN" {
		t.Error("French catalogue not loaded")
	}
}
