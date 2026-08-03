package restore_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/restore"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestRestoreIntegration(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	targetRoot := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
	})
	if err != nil {
		t.Fatal(err)
	}

	// Restore into empty target
	testdb.CreateFakeUserLayout(t, targetRoot)
	// Wipe target global to prove restore overwrites
	os.Remove(filepath.Join(targetRoot, "globalStorage", "state.vscdb"))

	err = restore.Run(restore.Options{
		ZipPath:     res.ZipPath,
		OutputDir:   outDir,
		UserDir:     targetRoot,
		Yes:         true,
		NoAutoClose: true,
	})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(targetRoot, "globalStorage", "state.vscdb")); err != nil {
		t.Fatal("global db not restored")
	}
}
