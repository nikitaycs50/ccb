package verify_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/testdb"
	"github.com/nikitaycs50/ccb/internal/verify"
)

func TestVerifyBackup(t *testing.T) {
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

	// capture not needed — verify prints to stdout
	if err := verify.Run(res.ZipPath); err != nil {
		t.Fatal(err)
	}
}

func TestVerifyBadZip(t *testing.T) {
	if err := verify.Run("/nonexistent/file.zip"); err == nil {
		t.Fatal("expected error for missing zip")
	}
}
