package paths_test

import (
	"os"
	"path/filepath"
	"testing"
	"time"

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

func TestMaxModTime(t *testing.T) {
	dir := t.TempDir()
	old := filepath.Join(dir, "old.txt")
	newF := filepath.Join(dir, "new.txt")
	os.WriteFile(old, []byte("a"), 0o644)
	os.WriteFile(newF, []byte("bbb"), 0o644)
	newer := time.Now().Add(2 * time.Hour)
	os.Chtimes(newF, newer, newer)

	got, err := paths.MaxModTime(dir)
	if err != nil {
		t.Fatal(err)
	}
	if got.Before(time.Now()) {
		t.Fatalf("expected recent max mtime, got %v", got)
	}
}

func TestDirCreatedTime(t *testing.T) {
	dir := t.TempDir()
	f := filepath.Join(dir, "only.txt")
	os.WriteFile(f, []byte("x"), 0o644)
	got, err := paths.DirCreatedTime(dir)
	if err != nil || got.IsZero() {
		t.Fatalf("created=%v err=%v", got, err)
	}
}

func TestListFiles(t *testing.T) {
	dir := t.TempDir()
	os.WriteFile(filepath.Join(dir, "b.txt"), []byte("bb"), 0o644)
	os.WriteFile(filepath.Join(dir, "a.txt"), []byte("a"), 0o644)

	files, total, err := paths.ListFiles(dir, 10)
	if err != nil || total != 2 || len(files) != 2 {
		t.Fatalf("files=%v total=%d err=%v", files, total, err)
	}
	if files[0].Name != "a.txt" || files[1].Name != "b.txt" {
		t.Fatalf("unexpected order: %+v", files)
	}

	files, total, err = paths.ListFiles(dir, 1)
	if err != nil || total != 2 || len(files) != 1 {
		t.Fatalf("limit failed: files=%v total=%d err=%v", files, total, err)
	}
}
