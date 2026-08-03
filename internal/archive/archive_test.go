package archive_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/archive"
	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestReadManifestAndVerifyZip(t *testing.T) {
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

	m, err := archive.ReadManifestFromZip(res.ZipPath)
	if err != nil {
		t.Fatal(err)
	}
	if m.Global == nil {
		t.Fatal("expected global entry")
	}
	if len(m.Workspaces) != 1 {
		t.Fatalf("expected 1 workspace, got %d", len(m.Workspaces))
	}
	if err := archive.VerifyZipIntegrity(res.ZipPath); err != nil {
		t.Fatal(err)
	}
}

func TestResolveZipPathFromDir(t *testing.T) {
	outDir := t.TempDir()
	zipPath := filepath.Join(outDir, "ccb-test-20260101-120000.zip")
	if err := os.WriteFile(zipPath, []byte("not a real zip"), 0o644); err != nil {
		t.Fatal(err)
	}
	got, err := archive.ResolveZipPath(outDir)
	if err != nil {
		t.Fatal(err)
	}
	if got != zipPath {
		t.Fatalf("got %s want %s", got, zipPath)
	}
}
