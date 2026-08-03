package paths_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestDiscover(t *testing.T) {
	root := t.TempDir()
	testdb.CreateFakeUserLayout(t, root)

	layout, err := paths.Discover(root)
	if err != nil {
		t.Fatal(err)
	}
	if layout.GlobalDB == "" {
		t.Fatal("expected global db")
	}
	if len(layout.Workspaces) != 1 {
		t.Fatalf("expected 1 workspace, got %d", len(layout.Workspaces))
	}
	if layout.Workspaces[0].ProjectPath != "/tmp/test-project" {
		t.Fatalf("unexpected project path: %s", layout.Workspaces[0].ProjectPath)
	}
}

func TestMatchWorkspace(t *testing.T) {
	ws := []paths.Workspace{{Hash: "abc123", ProjectPath: "/Users/me/project/foo"}}
	m, err := paths.MatchWorkspace(ws, "abc123")
	if err != nil || len(m) != 1 {
		t.Fatal("hash match failed")
	}
	m, err = paths.MatchWorkspace(ws, "/project/foo")
	if err != nil || len(m) != 1 {
		t.Fatal("path match failed")
	}
}

func TestParseWorkspaceJSON(t *testing.T) {
	p := paths.ParseWorkspaceJSON([]byte(`{"folder":"file:///Users/me/My%20Project"}`))
	if p == "" {
		t.Fatal("expected path")
	}
}

func TestDefaultUserDir(t *testing.T) {
	_, err := paths.DefaultUserDir()
	if err != nil {
		t.Fatal(err)
	}
}

func TestDirSize(t *testing.T) {
	dir := t.TempDir()
	f := filepath.Join(dir, "f")
	os.WriteFile(f, []byte("hello"), 0o644)
	n, err := paths.DirSize(dir)
	if err != nil || n != 5 {
		t.Fatalf("size=%d err=%v", n, err)
	}
}
