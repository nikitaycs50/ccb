package sqlitebak_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/sqlitebak"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestSnapshotAndHash(t *testing.T) {
	dir := t.TempDir()
	src := testdb.CreateFixture(t, dir, true)
	dest := filepath.Join(t.TempDir(), "copy.vscdb")

	if err := sqlitebak.Snapshot(src, dest); err != nil {
		t.Fatal(err)
	}
	if err := schema.IntegrityCheck(dest); err != nil {
		t.Fatal(err)
	}
	sha, size, err := sqlitebak.HashFile(dest)
	if err != nil || size == 0 || sha == "" {
		t.Fatalf("hash failed: sha=%s size=%d err=%v", sha, size, err)
	}
	info, _ := os.Stat(dest)
	if info.Size() == 0 {
		t.Fatal("empty snapshot")
	}
}
