package browse_test

import (
	"fmt"
	"os"
	"path/filepath"
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/testdb"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestDryRunDeleteFlowPreservesLayout(t *testing.T) {
	root := t.TempDir()
	if err := testdb.WriteFakeUserLayout(root); err != nil {
		t.Fatal(err)
	}
	hash2 := "def456abc789012345678901234567890"
	ws2 := filepath.Join(root, "workspaceStorage", hash2)
	if err := os.MkdirAll(ws2, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(ws2, "workspace.json"), []byte(`{"folder":"file:///tmp/other"}`), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(ws2, "state.vscdb"), []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}

	entries, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}
	if len(entries) < 2 {
		t.Fatalf("expected >=2 workspaces, got %d", len(entries))
	}
	startCount := len(entries)

	const width, height = 120, 40
	m := browse.NewModelForTest(entries, browse.Options{
		UserDir: root,
		DryRun:  true,
	})
	m.SetSizeForTest(width, height)

	m, views := browse.SimulateUpdates(m,
		browse.KeyPressForTest(' '),
		browse.KeyPressForTest('d'),
		browse.KeyPressForTest('y'),
		browse.KeyEnterForTest(),
	)

	for i, view := range views {
		if err := browse.AssertViewLayout(view, width, height); err != nil {
			t.Fatalf("frame %d layout: %v", i, err)
		}
	}

	if m.ModalOpenForTest() {
		t.Fatal("expected modal closed after dismissing done dialog")
	}
	if m.EntryCountForTest() != startCount {
		t.Fatalf("dry-run changed entry count: got %d want %d", m.EntryCountForTest(), startCount)
	}

	after, err := workspaces.Scan(root)
	if err != nil {
		t.Fatal(err)
	}
	if len(after) != startCount {
		t.Fatalf("disk scan count changed after dry-run: got %d want %d", len(after), startCount)
	}
}

func TestCancelDeleteRestoresBrowser(t *testing.T) {
	entries := fakeEntries(3)
	const width, height = 80, 24

	m := browse.NewModelForTest(entries, browse.Options{DryRun: true})
	m.SetSizeForTest(width, height)

	m, views := browse.SimulateUpdates(m,
		browse.KeyPressForTest('d'),
		browse.KeyPressForTest('n'),
	)

	if m.ModalOpenForTest() {
		t.Fatal("modal still open after cancel")
	}
	if m.EntryCountForTest() != 3 {
		t.Fatalf("entry count changed on cancel")
	}
	if err := browse.AssertViewLayout(views[len(views)-1], width, height); err != nil {
		t.Fatal(err)
	}
}

func fakeEntries(n int) []workspaces.Entry {
	out := make([]workspaces.Entry, n)
	for i := range out {
		out[i] = workspaces.Entry{
			Workspace: paths.Workspace{
				Hash:        fmt.Sprintf("%032d", i+1),
				ProjectPath: fmt.Sprintf("/tmp/project-%d", i+1),
			},
			SizeBytes: int64(1000 * (i + 1)),
			FileCount: 1,
		}
	}
	return out
}
