package browse

import (
	"strings"
	"testing"

	"github.com/charmbracelet/lipgloss"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestSplitPaneStyledCellsExactWidth(t *testing.T) {
	initStyles()

	const width = 100
	leftW := 42
	rightW := width - 3 - leftW

	left := []string{
		fadeCell("Workspaces · size ↓", leftW, titleStyle),
		workspaceRow(leftW, true, true, "/Users/me/my-app (missing)", "12 MB"),
	}
	right := []string{
		fadeCell("Details", rightW, titleStyle),
		fadeLabelValue("Project:  ", "/Users/me/my-app", rightW, lipgloss.NewStyle()),
		fadeLabelValue("Project exists: ", "no", rightW, warnStyle),
	}

	lines := drawSplitPane(width, 8, leftW, rightW, left, right)
	if len(lines) != 8 {
		t.Fatalf("expected 8 lines, got %d", len(lines))
	}
	for i, line := range lines {
		w := cellWidth(line)
		if w != width {
			t.Fatalf("line %d width=%d want %d\n%q", i+1, w, width, line)
		}
		if i > 0 && i < len(lines)-1 {
			if !strings.HasPrefix(line, boxV) || !strings.HasSuffix(strings.TrimRight(line, " "), boxV) {
				t.Fatalf("line %d missing side borders: %q", i+1, line)
			}
		}
	}
}

func TestRenderViewStyledExactWidth(t *testing.T) {
	entries := []workspaces.Entry{{
		Workspace: paths.Workspace{
			Hash:        "abc123def4567890abcdef1234567890",
			ProjectPath: "/Users/nikitay/DEV/APPS/NCR25",
		},
		SizeBytes:   95_000,
		FileCount:   5,
		MissingProj: true,
		Files: []paths.FileEntry{
			{Name: "state.vscdb", SizeBytes: 90_000},
			{Name: "workspace.json", SizeBytes: 142},
		},
		FilesTotal: 5,
	}}

	const width, height = 120, 40
	out := RenderViewForTest(entries, width, height)
	lines := strings.Split(out, "\n")
	if len(lines) != height {
		t.Fatalf("got %d lines want %d", len(lines), height)
	}
	for i, line := range lines {
		if w := cellWidth(line); w != width {
			t.Fatalf("line %d width=%d want %d", i+1, w, width)
		}
	}
}
