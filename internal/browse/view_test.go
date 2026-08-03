package browse_test

import (
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestViewFitsTerminalExactly(t *testing.T) {
	entries := []workspaces.Entry{{
		Workspace: paths.Workspace{
			Hash:        "abc123def4567890abcdef1234567890",
			ProjectPath: "/Users/me/sample-project/with/a/long/path",
		},
		SizeBytes:  12_000_000,
		FileCount:  3,
		MissingProj: true,
		Files: []paths.FileEntry{
			{Name: "state.vscdb", SizeBytes: 11_000_000},
			{Name: "workspace.json", SizeBytes: 200},
		},
		FilesTotal: 3,
	}}

	for _, tc := range []struct {
		width, height int
	}{
		{80, 24},
		{120, 40},
		{60, 15},
	} {
		out := browse.RenderViewForTest(entries, tc.width, tc.height)
		lines := strings.Split(out, "\n")
		if len(lines) != tc.height {
			t.Fatalf("%dx%d: got %d lines, want %d\n%s", tc.width, tc.height, len(lines), tc.height, out)
		}
		for i, line := range lines {
			w := browse.StringWidthForTest(line)
			if w != tc.width {
				t.Fatalf("%dx%d line %d width=%d want %d: %q", tc.width, tc.height, i+1, w, tc.width, line)
			}
		}
	}
}
