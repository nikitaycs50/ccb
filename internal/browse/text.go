package browse

import (
	"strings"

	"github.com/charmbracelet/lipgloss"
	"github.com/charmbracelet/x/ansi"
)

// sanitizeLine keeps each TUI row on a single terminal line.
func sanitizeLine(s string) string {
	s = strings.ReplaceAll(s, "\n", " ")
	s = strings.ReplaceAll(s, "\r", " ")
	s = strings.ReplaceAll(s, "\t", " ")
	return strings.TrimSpace(s)
}

// fadeCell renders text in one row, truncating with a dim ellipsis when too long.
func fadeCell(text string, width int, style lipgloss.Style) string {
	text = sanitizeLine(text)
	if width <= 0 {
		return ""
	}
	if cellWidth(text) <= width {
		return padWidth(style.Render(text), width)
	}
	if width <= 1 {
		return padWidth(dimStyle.Render("…"), width)
	}
	body := ansi.Truncate(text, width-1, "")
	return padWidth(style.Render(body)+dimStyle.Render("…"), width)
}

// fadeDim is fadeCell with dim style (hints, secondary text).
func fadeDim(text string, width int) string {
	return fadeCell(text, width, dimStyle)
}

// fadeLabelValue renders "Label: value" with the value faded if needed.
func fadeLabelValue(label, value string, width int, valueStyle lipgloss.Style) string {
	label = sanitizeLine(label)
	value = sanitizeLine(value)
	labelW := cellWidth(label)
	valueW := width - labelW
	if valueW < 4 {
		return fadeCell(label+value, width, lipgloss.NewStyle())
	}
	return label + fadeCell(value, valueW, valueStyle)
}

func padRight(s string, width int) string {
	s = sanitizeLine(s)
	w := cellWidth(s)
	if w >= width {
		return truncateWidth(s, width)
	}
	return strings.Repeat(" ", width-w) + s
}

func workspaceRow(innerW int, focused, selected bool, label, size string) string {
	labelW := innerW - 14
	if labelW < 4 {
		labelW = 4
	}
	prefix := " "
	textStyle := lipgloss.NewStyle()
	if focused {
		prefix = ">"
		textStyle = focusStyle
	}
	mark := "[ ]"
	if selected {
		mark = selectedMark.Render("[*]")
	}
	head := prefix + mark + " "
	headW := cellWidth(head)
	labelPart := fadeCell(label, labelW, textStyle)
	used := headW + cellWidth(labelPart)
	gap := innerW - used - 8
	if gap < 1 {
		gap = 1
	}
	return fitLineWidth(head+labelPart+strings.Repeat(" ", gap)+padRight(size, 8), innerW)
}

func fileRow(name, size string, innerW int) string {
	const indent = "  "
	sizeW := 8
	nameW := innerW - cellWidth(indent) - sizeW - 1
	if nameW < 4 {
		nameW = 4
	}
	namePart := fadeCell(name, nameW, lipgloss.NewStyle())
	gap := innerW - cellWidth(indent) - cellWidth(namePart) - sizeW
	if gap < 1 {
		gap = 1
	}
	return fitLineWidth(indent+namePart+strings.Repeat(" ", gap)+padRight(size, sizeW), innerW)
}

// FadeCellForTest exposes fade rendering for unit tests.
func FadeCellForTest(text string, width int) string {
	return fadeCell(text, width, lipgloss.NewStyle())
}
