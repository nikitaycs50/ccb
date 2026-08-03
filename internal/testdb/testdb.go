package testdb

import (
	"database/sql"
	"path/filepath"
	"testing"

	_ "modernc.org/sqlite"
)

func openDB(path string) (*sql.DB, error) {
	return sql.Open("sqlite", path)
}

// CreateFixture builds a minimal Cursor-like state.vscdb for tests.
func CreateFixture(t *testing.T, dir string, global bool) string {
	t.Helper()
	path := filepath.Join(dir, "state.vscdb")
	if err := writeFixture(dir, global); err != nil {
		t.Fatal(err)
	}
	return path
}

// CreateFakeUserLayout creates a minimal Cursor User tree for tests.
func CreateFakeUserLayout(t *testing.T, root string) {
	t.Helper()
	if err := WriteFakeUserLayout(root); err != nil {
		t.Fatal(err)
	}
}
