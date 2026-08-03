package browse

import (
	"github.com/charmbracelet/lipgloss"
	"github.com/nikitaycs50/ccb/internal/ui"
)

var (
	titleStyle      lipgloss.Style
	focusStyle      lipgloss.Style
	selectedMark    lipgloss.Style
	dimStyle        lipgloss.Style
	warnStyle       lipgloss.Style
	helpStyle       lipgloss.Style
	statusStyle     lipgloss.Style
	confirmStyle    lipgloss.Style
	modalBorderStyle lipgloss.Style
	modalTitleStyle  lipgloss.Style
	modalTextStyle   lipgloss.Style
	modalDimStyle    lipgloss.Style
	modalWarnStyle   lipgloss.Style
	modalPromptStyle lipgloss.Style
)

func initStyles() {
	if !ui.Enabled() {
		titleStyle = lipgloss.NewStyle().Bold(true)
		focusStyle = lipgloss.NewStyle().Bold(true)
		selectedMark = lipgloss.NewStyle()
		dimStyle = lipgloss.NewStyle()
		warnStyle = lipgloss.NewStyle().Bold(true)
		helpStyle = lipgloss.NewStyle()
		statusStyle = lipgloss.NewStyle()
		confirmStyle = lipgloss.NewStyle().Bold(true)
		modalBorderStyle = lipgloss.NewStyle()
		modalTitleStyle = lipgloss.NewStyle().Bold(true)
		modalTextStyle = lipgloss.NewStyle()
		modalDimStyle = lipgloss.NewStyle()
		modalWarnStyle = lipgloss.NewStyle().Bold(true)
		modalPromptStyle = lipgloss.NewStyle().Bold(true)
		return
	}
	titleStyle = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("39"))
	focusStyle = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("51"))
	selectedMark = lipgloss.NewStyle().Foreground(lipgloss.Color("42"))
	dimStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("240"))
	warnStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("214")).Bold(true)
	helpStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("240"))
	statusStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("245"))
	confirmStyle = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214"))
	// Modal: foreground-only styles — no background fill (avoids striped artifacts in iTerm).
	modalBorderStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("245"))
	modalTitleStyle = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214"))
	modalTextStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("252"))
	modalDimStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("245"))
	modalWarnStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("214")).Bold(true)
	modalPromptStyle = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("51"))
}
