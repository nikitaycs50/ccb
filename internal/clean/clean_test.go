package clean_test

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/nikitaycs50/ccb/internal/clean"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestCleanDryRun(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	// Make workspace old by touching mtime
	wsDB := filepath.Join(userRoot, "workspaceStorage", "abc123def4567890abcdef1234567890", "state.vscdb")
	old := time.Now().Add(-400 * 24 * time.Hour)
	os.Chtimes(wsDB, old, old)

	res, err := clean.Run(clean.Options{
		UserDir:     userRoot,
		OutputDir:   outDir,
		OlderThan:   "180d",
		BackupFirst: true,
		Yes:         true,
		DryRun:      true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if res.Removed != 1 {
		t.Fatalf("expected 1 candidate, got %d", res.Removed)
	}
	// Dir should still exist
	if _, err := os.Stat(filepath.Dir(wsDB)); err != nil {
		t.Fatal("workspace should not be deleted in dry-run")
	}
}

func TestCleanRequiresOlderThan(t *testing.T) {
	_, err := clean.Run(clean.Options{})
	if err == nil {
		t.Fatal("expected error")
	}
}
