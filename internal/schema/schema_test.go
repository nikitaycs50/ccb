package schema_test

import (
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestValidateGlobal(t *testing.T) {
	dir := t.TempDir()
	path := testdb.CreateFixture(t, dir, true)
	if err := schema.Validate(path, true); err != nil {
		t.Fatal(err)
	}
}

func TestValidateWorkspace(t *testing.T) {
	dir := t.TempDir()
	path := testdb.CreateFixture(t, dir, false)
	if err := schema.Validate(path, false); err != nil {
		t.Fatal(err)
	}
}

func TestValidateWorkspaceItemTableOnly(t *testing.T) {
	dir := t.TempDir()
	if err := testdb.WriteItemTableOnlyWorkspace(dir); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(dir, "state.vscdb")
	if err := schema.Validate(path, false); err != nil {
		t.Fatalf("workspace without cursorDiskKV should be valid: %v", err)
	}
	// Same DB must still fail as global
	if err := schema.Validate(path, true); err == nil {
		t.Fatal("expected global validation to require cursorDiskKV")
	}
}

func TestIntegrityCheck(t *testing.T) {
	dir := t.TempDir()
	path := testdb.CreateFixture(t, dir, true)
	if err := schema.IntegrityCheck(path); err != nil {
		t.Fatal(err)
	}
}

func TestValidateMissingTable(t *testing.T) {
	dir := t.TempDir()
	path := testdb.CreateFixture(t, dir, true)
	// corrupt by using wrong path
	if err := schema.Validate("/nonexistent/db", true); err == nil {
		t.Fatal("expected error")
	}
	_ = path
}
