package browse

import tea "github.com/charmbracelet/bubbletea"

// KeyPressForTest simulates a single rune key press.
func KeyPressForTest(r rune) tea.KeyMsg {
	return tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune{r}}
}

// KeyEnterForTest simulates the Enter key.
func KeyEnterForTest() tea.KeyMsg {
	return tea.KeyMsg{Type: tea.KeyEnter}
}
