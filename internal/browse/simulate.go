package browse

import (
	"fmt"
	"strings"

	tea "github.com/charmbracelet/bubbletea"
)

// SimulateUpdates drives the model through key/async messages (unit tests).
func SimulateUpdates(m model, msgs ...tea.Msg) (model, []string) {
	var views []string
	record := func() {
		if m.width > 0 && m.height > 0 {
			views = append(views, m.View())
		}
	}
	record()
	for _, msg := range msgs {
		var cmd tea.Cmd
		var next tea.Model
		next, cmd = m.Update(msg)
		m, _ = next.(model)
		record()
		for cmd != nil {
			asyncMsg := cmd()
			next, cmd = m.Update(asyncMsg)
			m, _ = next.(model)
			record()
		}
	}
	return m, views
}

// AssertViewLayout checks every line is exactly width×height with intact side borders on pane rows.
func AssertViewLayout(view string, width, height int) error {
	lines := strings.Split(view, "\n")
	if len(lines) != height {
		return fmt.Errorf("line count %d want %d", len(lines), height)
	}
	bodyEnd := height - 1
	for i, line := range lines {
		w := cellWidth(line)
		if w != width {
			return fmt.Errorf("line %d width %d want %d", i+1, w, width)
		}
		if i > 0 && i < bodyEnd-1 {
			trim := strings.TrimRight(line, " ")
			if strings.HasPrefix(trim, boxV) && strings.HasSuffix(trim, boxV) {
				if cellWidth(trim) < 3 {
					return fmt.Errorf("line %d broken pane borders", i+1)
				}
			}
		}
	}
	return nil
}

// ModalOpenForTest reports whether a modal is currently shown.
func (m model) ModalOpenForTest() bool { return m.modalPhase != modalNone }

// EntryCountForTest returns workspace count for unit tests.
func (m model) EntryCountForTest() int { return len(m.all) }
