package testdb

import (
	"os"
	"path/filepath"
)

// WriteFakeUserLayout creates a minimal Cursor User tree at root (non-test helper).
func WriteFakeUserLayout(root string) error {
	globalDir := filepath.Join(root, "globalStorage")
	wsDir := filepath.Join(root, "workspaceStorage", "abc123def4567890abcdef1234567890")
	if err := os.MkdirAll(globalDir, 0o755); err != nil {
		return err
	}
	if err := os.MkdirAll(wsDir, 0o755); err != nil {
		return err
	}
	if err := writeFixture(globalDir, true); err != nil {
		return err
	}
	if err := writeFixture(wsDir, false); err != nil {
		return err
	}
	return os.WriteFile(filepath.Join(wsDir, "workspace.json"), []byte(`{"folder":"file:///tmp/test-project"}`), 0o644)
}

func writeFixture(dir string, global bool) error {
	return writeFixtureOpts(dir, global, true)
}

// WriteItemTableOnlyWorkspace creates a workspace DB with ItemTable but no cursorDiskKV
// (common for old/idle Cursor workspace storage).
func WriteItemTableOnlyWorkspace(dir string) error {
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	return writeFixtureOpts(dir, false, false)
}

func writeFixtureOpts(dir string, global, withCursorDiskKV bool) error {
	path := filepath.Join(dir, "state.vscdb")
	db, err := openDB(path)
	if err != nil {
		return err
	}
	defer db.Close()
	if _, err := db.Exec(`CREATE TABLE ItemTable (key TEXT UNIQUE, value BLOB);`); err != nil {
		return err
	}
	if withCursorDiskKV {
		if _, err := db.Exec(`CREATE TABLE cursorDiskKV (key TEXT UNIQUE, value BLOB);`); err != nil {
			return err
		}
	}
	if global {
		_, err = db.Exec(`INSERT INTO cursorDiskKV (key, value) VALUES ('composerData:test-id', '{"composerId":"test-id"}')`)
	} else {
		_, err = db.Exec(`INSERT INTO ItemTable (key, value) VALUES ('composer.composerData', '{"allComposers":[]}')`)
	}
	return err
}
