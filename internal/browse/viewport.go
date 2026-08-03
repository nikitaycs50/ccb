package browse

import (
	"strings"

	"github.com/charmbracelet/x/ansi"
)

// fitViewport trims or pads output to exactly height lines and width columns.
func fitViewport(content string, width, height int) string {
	if width < 1 {
		width = 1
	}
	if height < 1 {
		height = 1
	}

	lines := strings.Split(content, "\n")
	// Drop trailing empty line from joins.
	for len(lines) > 0 && lines[len(lines)-1] == "" {
		lines = lines[:len(lines)-1]
	}

	if len(lines) > height {
		lines = lines[:height]
	}
	for len(lines) < height {
		lines = append(lines, "")
	}

	for i, line := range lines {
		lines[i] = fitLineWidth(line, width)
	}
	return strings.Join(lines, "\n")
}

func truncateWidth(s string, max int) string {
	s = sanitizeLine(s)
	if max <= 0 {
		return ""
	}
	if cellWidth(s) <= max {
		return s
	}
	if max <= 1 {
		return "…"
	}
	return ansi.Truncate(s, max, "…")
}

// FitViewportForTest exposes viewport fitting for unit tests.
func FitViewportForTest(content string, width, height int) string {
	return fitViewport(content, width, height)
}

// StringWidthForTest exposes ANSI-aware width counting for unit tests.
func StringWidthForTest(s string) int {
	return cellWidth(s)
}
