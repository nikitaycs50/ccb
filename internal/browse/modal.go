package browse

import (
	"fmt"
	"strings"

	"github.com/charmbracelet/x/ansi"
)

type modalPhase int

const (
	modalNone modalPhase = iota
	modalConfirm
	modalDeleting
	modalDone
	modalError
	modalHelp
)

type modalLineKind int

const (
	modalLineNormal modalLineKind = iota
	modalLineDim
	modalLineWarn
	modalLinePrompt
)

type modalLine struct {
	text string
	kind modalLineKind
}

func modalLinesPlain(rows ...string) []modalLine {
	out := make([]modalLine, len(rows))
	for i, row := range rows {
		out[i] = modalLine{text: row, kind: modalLineNormal}
	}
	return out
}

func padPlain(text string, width int) string {
	text = sanitizeLine(text)
	if width <= 0 {
		return ""
	}
	w := cellWidth(text)
	if w > width {
		return ansiTruncatePlain(text, width)
	}
	return text + strings.Repeat(" ", width-w)
}

func renderModalInner(text string, innerW int, kind modalLineKind) string {
	padded := padPlain(text, innerW)
	switch kind {
	case modalLineDim:
		return modalDimStyle.Render(padded)
	case modalLineWarn:
		return modalWarnStyle.Render(padded)
	case modalLinePrompt:
		return modalPromptStyle.Render(padded)
	default:
		return modalTextStyle.Render(padded)
	}
}

// drawModalBox renders a titled box; total width is innerW+2 cells.
func drawModalBox(innerW int, title string, content []modalLine) []string {
	if innerW < 10 {
		innerW = 10
	}
	top := modalTopBorder(innerW, title)
	bottom := boxBL + strings.Repeat(boxH, innerW) + boxBR

	lines := []string{fitLineWidth(top, innerW+2)}
	for _, row := range content {
		inner := renderModalInner(row.text, innerW, row.kind)
		rowStr := modalBorderStyle.Render(boxV) + inner + modalBorderStyle.Render(boxV)
		lines = append(lines, fitLineWidth(rowStr, innerW+2))
	}
	lines = append(lines, fitLineWidth(modalBorderStyle.Render(bottom), innerW+2))
	return lines
}

func modalTopBorder(innerW int, title string) string {
	title = sanitizeLine(title)
	title = " " + title + " "
	titleW := cellWidth(title)
	if titleW > innerW-2 {
		title = ansiTruncatePlain(title, innerW-2)
		titleW = cellWidth(title)
	}
	left := (innerW - titleW) / 2
	if left < 0 {
		left = 0
	}
	right := innerW - titleW - left
	if right < 0 {
		right = 0
	}
	styledTitle := modalTitleStyle.Render(title)
	leftPart := modalBorderStyle.Render(boxTL + strings.Repeat(boxH, left))
	rightPart := modalBorderStyle.Render(strings.Repeat(boxH, right) + boxTR)
	return leftPart + styledTitle + rightPart
}

func ansiTruncatePlain(s string, max int) string {
	if cellWidth(s) <= max {
		return s
	}
	if max <= 1 {
		return "…"
	}
	var b strings.Builder
	w := 0
	for _, r := range s {
		rw := cellWidth(string(r))
		if w+rw > max-1 {
			break
		}
		b.WriteRune(r)
		w += rw
	}
	return b.String() + "…"
}

// overlayModal dims the browse UI and paints a centered modal box on top.
func overlayModal(screen []string, width, height int, title string, content []modalLine) []string {
	if len(screen) == 0 {
		return screen
	}
	innerW := width - 6
	if innerW > 58 {
		innerW = 58
	}
	if innerW < 24 {
		innerW = width - 4
		if innerW < 16 {
			innerW = 16
		}
	}

	box := drawModalBox(innerW, title, content)
	boxW := innerW + 2
	startY := (height - len(box)) / 2
	if startY < 0 {
		startY = 0
	}

	out := make([]string, len(screen))
	for i, line := range screen {
		inModal := i >= startY && i < startY+len(box)
		if inModal {
			out[i] = fitLineWidth("", width)
			continue
		}
		// Strip existing ANSI before dimming — avoids width drift and layout artifacts.
		out[i] = fitLineWidth(dimStyle.Render(ansi.Strip(line)), width)
	}

	for i, boxLine := range box {
		y := startY + i
		if y >= len(out) {
			break
		}
		padLeft := (width - boxW) / 2
		if padLeft < 0 {
			padLeft = 0
		}
		out[y] = fitLineWidth(strings.Repeat(" ", padLeft)+boxLine, width)
	}
	return out
}

func (m model) buildModalContent(innerW int) (title string, lines []modalLine) {
	switch m.modalPhase {
	case modalConfirm:
		return m.buildConfirmModal(innerW)
	case modalDeleting:
		return m.buildDeletingModal(innerW)
	case modalDone:
		return m.buildDoneModal(innerW)
	case modalError:
		return m.buildErrorModal(innerW)
	case modalHelp:
		return m.buildHelpModal(innerW)
	default:
		return "", nil
	}
}

func (m model) buildConfirmModal(innerW int) (string, []modalLine) {
	targets := m.modalTargets
	var total int64
	for _, e := range targets {
		total += e.SizeBytes
	}

	lines := []modalLine{
		{text: fmt.Sprintf("%d workspace(s) · ~%s", len(targets), formatBytes(total))},
		{text: ""},
	}
	if m.opts.DryRun {
		lines = append(lines, modalLine{text: "(dry-run — nothing will be removed)", kind: modalLineDim})
	} else if !m.opts.BackupFirst {
		lines = append(lines, modalLine{text: "No backup-first — data is not recoverable", kind: modalLineWarn})
	} else {
		lines = append(lines, modalLine{text: "Backup zip(s) will be written first", kind: modalLineDim})
	}
	lines = append(lines, modalLine{text: ""})

	const maxShow = 5
	for i, e := range targets {
		if i >= maxShow {
			lines = append(lines, modalLine{
				text: fmt.Sprintf("… and %d more", len(targets)-maxShow),
				kind: modalLineDim,
			})
			break
		}
		label := projectLabel(e.Workspace.ProjectPath, e.MissingProj)
		lines = append(lines, modalLine{text: "· " + label, kind: modalLineDim})
	}
	lines = append(lines,
		modalLine{text: ""},
		modalLine{text: "y  confirm          n  cancel", kind: modalLinePrompt},
	)
	return "Delete workspace storage?", lines
}

func (m model) buildDeletingModal(innerW int) (string, []modalLine) {
	total := m.deleteTotal
	if total < 1 {
		total = len(m.modalTargets)
	}
	step := m.deleteProgress
	if step < 0 {
		step = 0
	}
	hash := shortHash(m.deleteCurrentHash)
	if hash == "" && step > 0 && step <= len(m.modalTargets) {
		hash = shortHash(m.modalTargets[step-1].Workspace.Hash)
	}

	lines := []modalLine{
		{text: fmt.Sprintf("[%d/%d] %s", step, total, hash)},
		{text: ""},
	}
	if m.opts.DryRun {
		lines = append(lines, modalLine{text: "simulating…", kind: modalLineDim})
	} else if m.opts.BackupFirst {
		lines = append(lines, modalLine{text: "backing up and removing…", kind: modalLineDim})
	} else {
		lines = append(lines, modalLine{text: "removing…", kind: modalLineDim})
	}
	return "Deleting…", lines
}

func (m model) buildDoneModal(innerW int) (string, []modalLine) {
	res := m.deleteResult
	if m.opts.DryRun {
		title := "Dry-run complete"
		lines := []modalLine{
			{text: fmt.Sprintf("Would remove %d workspace(s)", res.Removed)},
			{text: fmt.Sprintf("Would reclaim %s", formatBytes(res.BytesFreed))},
			{text: ""},
			{text: "Nothing was deleted", kind: modalLineDim},
			{text: ""},
			{text: "Press Enter to continue", kind: modalLinePrompt},
		}
		return title, lines
	}

	title := "Delete complete"
	lines := []modalLine{
		{text: fmt.Sprintf("Removed %d workspace(s)", res.Removed)},
		{text: fmt.Sprintf("Reclaimed %s", formatBytes(res.BytesFreed))},
	}
	if res.BackupPath != "" {
		lines = append(lines,
			modalLine{text: ""},
			modalLine{text: "Backup: " + res.BackupPath, kind: modalLineDim},
		)
	}
	lines = append(lines,
		modalLine{text: ""},
		modalLine{text: "Press Enter to continue", kind: modalLinePrompt},
	)
	return title, lines
}

func (m model) buildErrorModal(innerW int) (string, []modalLine) {
	msg := "unknown error"
	if m.deleteErr != nil {
		msg = m.deleteErr.Error()
	}
	lines := []modalLine{
		{text: msg, kind: modalLineWarn},
		{text: ""},
		{text: "Press Enter to continue", kind: modalLinePrompt},
	}
	return "Delete failed", lines
}

func (m model) buildHelpModal(innerW int) (string, []modalLine) {
	_ = innerW
	lines := []modalLine{
		{text: "Navigation", kind: modalLineDim},
		{text: "  j/k, ↑/↓        move selection"},
		{text: "  PgUp/PgDn       page up/down"},
		{text: "  Home/End        first/last item"},
		{text: ""},
		{text: "Sort", kind: modalLineDim},
		{text: "  s               size (toggle ↑/↓)"},
		{text: "  t               last used date"},
		{text: "  p               project path A→Z"},
		{text: ""},
		{text: "Selection", kind: modalLineDim},
		{text: "  Space           toggle row"},
		{text: "  a               select all visible"},
		{text: "  A               clear selection"},
		{text: ""},
		{text: "Actions", kind: modalLineDim},
		{text: "  /               filter by path/hash"},
		{text: "  Enter           refresh file list"},
		{text: "  d               delete (with confirm)"},
		{text: "  h, ?            this help"},
		{text: "  q, Ctrl+C       quit"},
		{text: ""},
		{text: "Esc or Enter to close", kind: modalLinePrompt},
	}
	maxInner := m.height - 6
	if maxInner < 6 {
		maxInner = 6
	}
	if len(lines) > maxInner {
		lines = lines[:maxInner-1]
		lines = append(lines, modalLine{text: "…", kind: modalLineDim})
	}
	return "Help", lines
}

// DrawModalBoxForTest exposes modal box rendering for unit tests.
func DrawModalBoxForTest(innerW int, title string, content []string) []string {
	return drawModalBox(innerW, title, modalLinesPlain(content...))
}

// OverlayModalForTest exposes modal overlay placement for unit tests.
func OverlayModalForTest(screen []string, width, height int, title string, content []string) []string {
	return overlayModal(screen, width, height, title, modalLinesPlain(content...))
}
