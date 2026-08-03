package workspaces_test

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/nikitaycs50/ccb/internal/testdb"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestScan(t *testing.T) {
	root := t.TempDir()
	testdb.CreateFakeUserLayout(t, root)

	entries, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}
	if len(entries) != 1 {
		t.Fatalf("expected 1 entry, got %d", len(entries))
	}
	e := entries[0]
	if e.Workspace.ProjectPath != "/tmp/test-project" {
		t.Fatalf("project path: %s", e.Workspace.ProjectPath)
	}
	if e.SizeBytes <= 0 || e.FileCount == 0 {
		t.Fatalf("expected size and files, got size=%d files=%d", e.SizeBytes, e.FileCount)
	}
}

func TestRemoveDryRun(t *testing.T) {
	root := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, root)

	entries, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}

	res, err := workspaces.Remove(entries, workspaces.RemoveOptions{
		OutputDir:   outDir,
		UserDir:     root,
		BackupFirst: true,
		Yes:         true,
		DryRun:      true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if res.Removed != 1 {
		t.Fatalf("expected 1 removed in dry-run, got %d", res.Removed)
	}
	wsDir := filepath.Join(root, "workspaceStorage", "abc123def4567890abcdef1234567890")
	if _, err := os.Stat(wsDir); err != nil {
		t.Fatal("workspace should still exist after dry-run")
	}
}

func TestMissingProject(t *testing.T) {
	root := t.TempDir()
	testdb.CreateFakeUserLayout(t, root)

	entries, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}
	if !entries[0].MissingProj {
		t.Fatal("expected missing project path")
	}
}

func TestLastUsedFromNewerFile(t *testing.T) {
	root := t.TempDir()
	testdb.CreateFakeUserLayout(t, root)
	wsDir := filepath.Join(root, "workspaceStorage", "abc123def4567890abcdef1234567890")
	extra := filepath.Join(wsDir, "extra.log")
	os.WriteFile(extra, []byte("log"), 0o644)
	newer := time.Now().Add(24 * time.Hour)
	os.Chtimes(extra, newer, newer)

	entries, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}
	if entries[0].LastUsedAt.Before(time.Now()) {
		t.Fatalf("expected recent last used, got %v", entries[0].LastUsedAt)
	}
}
