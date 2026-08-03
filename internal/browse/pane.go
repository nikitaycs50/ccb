package browse

import (
	"strings"
)

const (
	boxTL = "┌"
	boxTR = "┐"
	boxBL = "└"
	boxBR = "┘"
	boxH  = "─"
	boxV  = "│"
	boxTM = "┬" // top middle (split)
	boxBM = "┴" // bottom middle (split)
)

// drawSplitPane renders one MC-style dual pane with a shared vertical divider.
// Total line width is exactly width cells; total line count is exactly height.
func drawSplitPane(width, height int, leftInnerW, rightInnerW int, leftContent, rightContent []string) []string {
	if width < 5 {
		width = 5
	}
	if height < 3 {
		height = 3
	}
	contentH := height - 2
	leftContent = padInnerLines(leftContent, contentH)
	rightContent = padInnerLines(rightContent, contentH)

	top := boxTL + strings.Repeat(boxH, leftInnerW) + boxTM + strings.Repeat(boxH, rightInnerW) + boxTR
	bottom := boxBL + strings.Repeat(boxH, leftInnerW) + boxBM + strings.Repeat(boxH, rightInnerW) + boxBR

	lines := make([]string, 0, height)
	lines = append(lines, fitLineWidth(top, width))
	for i := 0; i < contentH; i++ {
		left := ""
		right := ""
		if i < len(leftContent) {
			left = leftContent[i]
		}
		if i < len(rightContent) {
			right = rightContent[i]
		}
		row := boxV + padWidth(left, leftInnerW) + boxV + padWidth(right, rightInnerW) + boxV
		lines = append(lines, fitLineWidth(row, width))
	}
	lines = append(lines, fitLineWidth(bottom, width))
	return lines
}

func fitLineWidth(s string, width int) string {
	w := cellWidth(s)
	if w == width {
		return s
	}
	if w > width {
		return truncateWidth(s, width)
	}
	return s + strings.Repeat(" ", width-w)
}

func padWidth(s string, width int) string {
	s = sanitizeLine(s)
	w := cellWidth(s)
	if w >= width {
		return truncateWidth(s, width)
	}
	return s + strings.Repeat(" ", width-w)
}

// DrawSplitPaneForTest exposes split pane rendering for unit tests.
func DrawSplitPaneForTest(width, height, leftW, rightW int, left, right []string) []string {
	return drawSplitPane(width, height, leftW, rightW, left, right)
}

// SplitTopLineForTest returns the top border line for assertions.
func SplitTopLineForTest(width, leftW, rightW int) string {
	return boxTL + strings.Repeat(boxH, leftW) + boxTM + strings.Repeat(boxH, rightW) + boxTR
}
