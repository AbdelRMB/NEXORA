package platform

import (
	"os"
	"path/filepath"
	"testing"
)

// It leaves a small folder in the recycle bin, so it only runs when
// NEXORA_TEST_TRASH=1.
func TestMoveToTrashRemovesTheFolder(t *testing.T) {
	if os.Getenv("NEXORA_TEST_TRASH") != "1" {
		t.Skip("set NEXORA_TEST_TRASH=1 to run")
	}
	dir := filepath.Join(t.TempDir(), "nexora-trash-test")
	if err := os.MkdirAll(filepath.Join(dir, "sub"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "sub", "f.txt"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := MoveToTrash(dir); err != nil {
		t.Fatalf("MoveToTrash: %v", err)
	}
	if _, err := os.Stat(dir); !os.IsNotExist(err) {
		t.Fatalf("folder still exists: %v", err)
	}
}
