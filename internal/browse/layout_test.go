package browse_test

import (
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/browse"
)

func TestFitViewportExactSize(t *testing.T) {
	in := "line1\nline2\nline3\nline4"
	out := browse.FitViewportForTest(in, 10, 3)
	lines := strings.Split(out, "\n")
	if len(lines) != 3 {
		t.Fatalf("expected 3 lines, got %d: %q", len(lines), out)
	}
	if !strings.HasPrefix(lines[0], "line1") || !strings.HasPrefix(lines[1], "line2") || !strings.HasPrefix(lines[2], "line3") {
		t.Fatalf("unexpected lines: %q", lines)
	}
}

func TestFitViewportPadsShort(t *testing.T) {
	out := browse.FitViewportForTest("one", 5, 4)
	if strings.Count(out, "\n") != 3 {
		t.Fatalf("expected 4 lines total, got %q", out)
	}
}

func TestFitViewportTruncatesWide(t *testing.T) {
	out := browse.FitViewportForTest("hello world", 5, 1)
	if browse.StringWidthForTest(out) > 5 {
		t.Fatalf("line too wide: %q", out)
	}
}

func TestComputeDimensionsFitsTerminal(t *testing.T) {
	d := browse.ComputeDimensionsForTest(120, 40, false)
	if d.BodyHeight+d.FooterLines != 40 {
		t.Fatalf("vertical mismatch: body=%d footer=%d height=40", d.BodyHeight, d.FooterLines)
	}
	if d.InnerLeft+d.InnerRight+3 != 120 {
		t.Fatalf("horizontal mismatch: left=%d right=%d width=120", d.InnerLeft, d.InnerRight)
	}
}

func TestSplitPaneUnifiedFrame(t *testing.T) {
	const width = 80
	leftW := 34
	rightW := width - 3 - leftW
	lines := browse.DrawSplitPaneForTest(width, 10, leftW, rightW, []string{"L"}, []string{"R"})
	if len(lines) != 10 {
		t.Fatalf("expected 10 lines, got %d", len(lines))
	}
	top := lines[0]
	if !strings.Contains(top, "┬") || !strings.HasPrefix(top, "┌") || !strings.HasSuffix(strings.TrimRight(top, " "), "┐") {
		t.Fatalf("broken top frame: %q", top)
	}
	bottom := lines[len(lines)-1]
	if !strings.Contains(bottom, "┴") || !strings.HasPrefix(bottom, "└") {
		t.Fatalf("broken bottom frame: %q", bottom)
	}
	for i, line := range lines {
		if browse.StringWidthForTest(line) != width {
			t.Fatalf("line %d width=%d want %d: %q", i+1, browse.StringWidthForTest(line), width, line)
		}
	}
}
