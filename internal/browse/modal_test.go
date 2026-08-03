package browse_test

import (
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestModalOverlayExactWidth(t *testing.T) {
	screen := []string{
		strings.Repeat("x", 40),
		strings.Repeat("x", 40),
		strings.Repeat("x", 40),
	}
	out := browse.OverlayModalForTest(screen, 40, 3, "Confirm", []string{"line one", "line two"})
	if len(out) != 3 {
		t.Fatalf("expected 3 lines, got %d", len(out))
	}
	for i, line := range out {
		if browse.StringWidthForTest(line) != 40 {
			t.Fatalf("line %d width=%d want 40", i+1, browse.StringWidthForTest(line))
		}
	}
}

func TestModalBoxInnerWidthConsistent(t *testing.T) {
	lines := browse.DrawModalBoxForTest(40, "Delete workspace storage?", []string{
		"1 workspace(s) · ~115 kB",
		"",
		"Backup zip(s) will be written first",
		"",
		"· (missing) /Users/me/project",
		"",
		"y  confirm          n  cancel",
	})
	for i, line := range lines {
		w := browse.StringWidthForTest(line)
		if w != 42 {
			t.Fatalf("line %d width=%d want 42: %q", i+1, w, line)
		}
	}
}

func TestHelpModal(t *testing.T) {
	entries := []workspaces.Entry{{
		Workspace: paths.Workspace{
			Hash:        "abc123def4567890abcdef1234567890",
			ProjectPath: "/tmp/project",
		},
		SizeBytes: 1000,
	}}

	const width, height = 80, 24
	m := browse.NewModelForTest(entries, browse.Options{})
	m.SetSizeForTest(width, height)

	m, views := browse.SimulateUpdates(m,
		browse.KeyPressForTest('h'),
		browse.KeyPressForTest('h'),
	)

	if !strings.Contains(views[len(views)/2], "Help") {
		t.Fatalf("expected help modal: %q", views[len(views)/2])
	}
	if m.ModalOpenForTest() {
		t.Fatal("help modal should close on second h")
	}
	if err := browse.AssertViewLayout(views[len(views)-1], width, height); err != nil {
		t.Fatal(err)
	}
}

func TestViewWithConfirmModal(t *testing.T) {
	entries := []workspaces.Entry{{
		Workspace: paths.Workspace{
			Hash:        "abc123def4567890abcdef1234567890",
			ProjectPath: "/tmp/project",
		},
		SizeBytes: 1000,
	}}

	m := browse.NewModelForTest(entries, browse.Options{})
	m.SetSizeForTest(80, 24)
	m.SetModalConfirmForTest([]workspaces.Entry{entries[0]})
	out := m.ViewForTest()
	lines := strings.Split(out, "\n")
	if len(lines) != 24 {
		t.Fatalf("expected 24 lines, got %d", len(lines))
	}
	if !strings.Contains(out, "Delete workspace storage?") {
		t.Fatalf("expected confirm modal in view: %q", out)
	}
	if !strings.Contains(out, "y  confirm") {
		t.Fatalf("expected prompt in modal: %q", out)
	}
}
