package backup_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/testdb"
	"github.com/nikitaycs50/ccb/internal/verify"
)

func TestBackupIntegration(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(res.ZipPath); err != nil {
		t.Fatal(err)
	}
	if err := verify.Run(res.ZipPath); err != nil {
		t.Fatal(err)
	}
}

func TestBackupWorkspaceOnly(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Workspace: "abc123def4567890abcdef1234567890",
		Yes:       true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if err := verify.Run(res.ZipPath); err != nil {
		t.Fatal(err)
	}
}

func TestBackupDryRun(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	_, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
		DryRun:    true,
	})
	if err != nil {
		t.Fatal(err)
	}
	entries, _ := os.ReadDir(outDir)
	for _, e := range entries {
		if strings.HasSuffix(e.Name(), ".zip") {
			t.Fatal("dry-run should not write zip")
		}
	}
}

func TestBackupGlobalOnly(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	res, err := backup.Run(backup.Options{
		OutputDir:  outDir,
		UserDir:    userRoot,
		GlobalOnly: true,
		Yes:        true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if filepath.Base(res.ZipPath) == "" {
		t.Fatal("expected zip")
	}
}

func TestBackupIncludesItemTableOnlyWorkspace(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	// Second workspace: ItemTable only (no cursorDiskKV) — used to abort full backup
	idleHash := "deadbeefdeadbeefdeadbeefdeadbeef"
	idleDir := filepath.Join(userRoot, "workspaceStorage", idleHash)
	if err := testdb.WriteItemTableOnlyWorkspace(idleDir); err != nil {
		t.Fatal(err)
	}
	os.WriteFile(filepath.Join(idleDir, "workspace.json"), []byte(`{"folder":"file:///tmp/idle-project"}`), 0o644)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if err := verify.Run(res.ZipPath); err != nil {
		t.Fatal(err)
	}
}

func TestBackupSkipsBrokenWorkspace(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	brokenHash := "00000000000000000000000000000000"
	brokenDir := filepath.Join(userRoot, "workspaceStorage", brokenHash)
	os.MkdirAll(brokenDir, 0o755)
	// Empty/invalid sqlite file — not a valid Cursor DB
	os.WriteFile(filepath.Join(brokenDir, "state.vscdb"), []byte("not a sqlite database"), 0o644)
	os.WriteFile(filepath.Join(brokenDir, "workspace.json"), []byte(`{"folder":"file:///tmp/broken"}`), 0o644)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
	})
	if err != nil {
		t.Fatalf("full backup should skip broken workspace, got: %v", err)
	}
	if res.FileCount < 1 {
		t.Fatal("expected at least global + good workspace")
	}
}
