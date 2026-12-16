package app

import (
	"context"
	"os"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

func TestBackupService(t *testing.T) {
	ctx := context.Background()
	dataDir := t.TempDir()
	relaunched := 0
	s := NewBackupService(db.NewBackups(testdb.Open(t), t.TempDir(), core.SystemClock{}), dataDir,
		func() error { relaunched++; return nil }, nil)

	made, err := s.Create(ctx)
	if err != nil {
		t.Fatal(err)
	}
	list, err := s.List(ctx)
	if err != nil || len(list) != 1 || list[0].Name != made.Name || list[0].Kind != db.BackupManual {
		t.Fatalf("list = %+v, %v", list, err)
	}
	for _, name := range []string{"", "../nexora.db", `C:\nexora-manual-20260101-000000.db`} {
		if err := s.Restore(ctx, name); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("restore %q: %v", name, err)
		}
	}
	if relaunched != 0 {
		t.Fatal("relaunched for an invalid backup")
	}
	if err := s.Restore(ctx, made.Name); err != nil {
		t.Fatal(err)
	}
	if relaunched != 1 {
		t.Error("not relaunched")
	}
	if _, err := os.Stat(filepath.Join(dataDir, "restore.json")); err != nil {
		t.Errorf("restore not scheduled: %v", err)
	}
}
