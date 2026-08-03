package browse_test

import (
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
)

func TestFadeCellSingleLine(t *testing.T) {
	long := strings.Repeat("x", 200)
	out := browse.FadeCellForTest(long, 20)
	if strings.Contains(out, "\n") {
		t.Fatalf("fade output must be single line: %q", out)
	}
	if browse.StringWidthForTest(out) != 20 {
		t.Fatalf("fade width=%d want 20: %q", browse.StringWidthForTest(out), out)
	}
}

func TestFadeCellSanitizesNewlines(t *testing.T) {
	out := browse.FadeCellForTest("line one\nline two", 30)
	if strings.Contains(out, "\n") {
		t.Fatalf("newlines should be removed: %q", out)
	}
}
