package browse_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestSplitPaneExactHeight(t *testing.T) {
	lines := browse.DrawSplitPaneForTest(60, 10, 25, 32, []string{"one"}, []string{"two"})
	if len(lines) != 10 {
		t.Fatalf("expected 10 lines, got %d", len(lines))
	}
}

func TestPageUpDown(t *testing.T) {
	var entries []workspaces.Entry
	for i := 0; i < 30; i++ {
		entries = append(entries, workspaces.Entry{
			Workspace: paths.Workspace{
				Hash:        "hash" + string(rune('a'+i%26)),
				ProjectPath: "/proj/" + string(rune('a'+i%26)),
			},
			SizeBytes: int64(i + 1),
		})
	}
	offset, cursor := browse.PageScrollForTest(entries, 80, 24, 15, "pgdown")
	if cursor <= 0 {
		t.Fatalf("pgdown should advance cursor, got cursor=%d offset=%d", cursor, offset)
	}
	offset2, cursor2 := browse.PageScrollForTest(entries, 80, 24, cursor, "pgup")
	if cursor2 >= cursor || offset2 > offset {
		t.Fatalf("pgup should retreat: before=%d/%d after=%d/%d", cursor, offset, cursor2, offset2)
	}
}
