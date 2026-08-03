package browse_test

import (
	"testing"
	"time"

	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

func TestSortBySizeDesc(t *testing.T) {
	all := []workspaces.Entry{
		{Workspace: paths.Workspace{Hash: "a"}, SizeBytes: 100},
		{Workspace: paths.Workspace{Hash: "b"}, SizeBytes: 500},
		{Workspace: paths.Workspace{Hash: "c"}, SizeBytes: 200},
	}
	order := browse.SortVisibleForTest(all, "size", true)
	if all[order[0]].SizeBytes != 500 || all[order[1]].SizeBytes != 200 {
		t.Fatalf("unexpected size order: %v", order)
	}
}

func TestSortByDateDesc(t *testing.T) {
	old := time.Date(2024, 1, 1, 0, 0, 0, 0, time.UTC)
	newer := time.Date(2025, 6, 1, 0, 0, 0, 0, time.UTC)
	all := []workspaces.Entry{
		{Workspace: paths.Workspace{Hash: "a"}, LastUsedAt: old},
		{Workspace: paths.Workspace{Hash: "b"}, LastUsedAt: newer},
	}
	order := browse.SortVisibleForTest(all, "date", true)
	if !all[order[0]].LastUsedAt.Equal(newer) {
		t.Fatalf("expected newest first, got %v", all[order[0]].LastUsedAt)
	}
}
