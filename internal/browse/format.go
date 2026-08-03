package browse

import (
	"fmt"
	"strings"
	"time"

	"github.com/dustin/go-humanize"
)

func formatBytes(n int64) string {
	return humanize.Bytes(uint64(n))
}

func formatDate(t time.Time) string {
	if t.IsZero() {
		return "—"
	}
	return t.Format("2006-01-02 15:04")
}

func projectLabel(project string, missing bool) string {
	if project == "" {
		if missing {
			return "(unknown, missing)"
		}
		return "(unknown)"
	}
	if missing {
		return "(missing) " + project
	}
	return project
}

func truncate(s string, max int) string {
	if max <= 3 || len(s) <= max {
		return s
	}
	return s[:max-1] + "…"
}

func matchesFilter(project, hash, filter string) bool {
	if filter == "" {
		return true
	}
	f := strings.ToLower(filter)
	if strings.Contains(strings.ToLower(hash), f) {
		return true
	}
	if strings.Contains(strings.ToLower(project), f) {
		return true
	}
	return false
}

// MatchFilterForTest exposes filter matching for unit tests.
func MatchFilterForTest(project, hash, filter string) bool {
	return matchesFilter(project, hash, filter)
}

func shortHash(hash string) string {
	if len(hash) <= 16 {
		return hash
	}
	return hash[:16] + "…"
}

func selectedSummary(count int, bytes int64) string {
	if count == 0 {
		return "none selected"
	}
	return fmt.Sprintf("%d selected · %s", count, formatBytes(bytes))
}
