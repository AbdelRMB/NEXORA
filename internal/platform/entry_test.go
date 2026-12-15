package platform

import (
	"os"
	"path/filepath"
	"testing"
)

// EntryAttributes reads the attributes already returned by the directory
// listing: a plain file and folder have none of the special flags.
func TestEntryAttributesOfPlainEntries(t *testing.T) {
	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "file.txt"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(filepath.Join(dir, "folder"), 0o750); err != nil {
		t.Fatal(err)
	}
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	if len(entries) != 2 {
		t.Fatalf("entries = %d, want 2", len(entries))
	}
	for _, e := range entries {
		attrs := EntryAttributes(e)
		if attrs.ReparsePoint || attrs.Offline || attrs.RecallOnOpen || attrs.RecallOnDataAccess {
			t.Errorf("%s: unexpected attributes %+v", e.Name(), attrs)
		}
	}
}

// IsSSD never fails: an unknown or invalid volume reports "unknown".
func TestIsSSDRejectsInvalidRoots(t *testing.T) {
	for _, root := range []string{"", "x", "relative/path"} {
		if ssd, known := IsSSD(root); ssd || known {
			t.Errorf("IsSSD(%q) = %v, %v, want false, false", root, ssd, known)
		}
	}
}
