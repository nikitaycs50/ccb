package browse_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
)

func TestMatchesFilter(t *testing.T) {
	tests := []struct {
		project, hash, filter string
		want                  bool
	}{
		{"/Users/me/foo", "abc123", "", true},
		{"/Users/me/foo", "abc123", "foo", true},
		{"/Users/me/foo", "abc123", "abc", true},
		{"/Users/me/foo", "abc123", "bar", false},
	}
	for _, tc := range tests {
		if got := browseMatches(tc.project, tc.hash, tc.filter); got != tc.want {
			t.Fatalf("filter %q on %q/%q = %v want %v", tc.filter, tc.project, tc.hash, got, tc.want)
		}
	}
}

func browseMatches(project, hash, filter string) bool {
	// matchesFilter is unexported; exercise via duplicate logic in test helper
	return browse.MatchFilterForTest(project, hash, filter)
}
