package browse

import (
	"fmt"
	"os"
	"strings"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

type model struct {
	all        []workspaces.Entry
	visible    []int
	cursor     int
	listOffset int
	selected   map[int]bool
	sortBy     sortField
	sortDesc   bool
	filter     string
	filtering  bool
	modalPhase modalPhase
	modalTargets []workspaces.Entry
	deleteProgress int
	deleteTotal    int
	deleteCurrentHash string
	deleteResult   workspaces.RemoveResult
	deleteErr      error
	deleting   bool
	opts       Options
	width      int
	height     int
	status     string
	err        error
	quitting   bool
}

func newModel(entries []workspaces.Entry, opts Options) model {
	m := model{
		all:      entries,
		selected: make(map[int]bool),
		opts:     opts,
	}
	m.rebuildVisible()
	return m
}

func (m model) Init() tea.Cmd {
	return tea.WindowSize()
}

func (m model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.width = msg.Width
		m.height = msg.Height
		m.ensureCursorVisible(m.layout().ListVisible)
		return m, nil
	case deleteStepDoneMsg:
		return m.handleDeleteStep(msg)
	case rescanDoneMsg:
		m.deleting = false
		m.applyRescan(msg)
		return m, nil
	case tea.KeyMsg:
		if m.modalPhase == modalDeleting {
			return m, nil
		}
		if m.modalPhase == modalConfirm {
			return m.handleConfirmModalKey(msg)
		}
		if m.modalPhase == modalDone || m.modalPhase == modalError || m.modalPhase == modalHelp {
			return m.handleDismissModalKey(msg)
		}
		if m.filtering {
			return m.handleFilterKey(msg)
		}
		return m.handleKey(msg)
	}
	return m, nil
}

func (m model) handleKey(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	d := m.layout()
	switch msg.String() {
	case "ctrl+c", "q":
		m.quitting = true
		return m, tea.Quit
	case "up", "k":
		if m.cursor > 0 {
			m.cursor--
			m.ensureCursorVisible(d.ListVisible)
		}
	case "down", "j":
		if m.cursor < len(m.visible)-1 {
			m.cursor++
			m.ensureCursorVisible(d.ListVisible)
		}
	case "pgup":
		m.pageUp()
	case "pgdown":
		m.pageDown()
	case "home":
		m.cursor = 0
		m.listOffset = 0
	case "end":
		if len(m.visible) > 0 {
			m.cursor = len(m.visible) - 1
			m.ensureCursorVisible(d.ListVisible)
		}
	case " ":
		if idx := m.focusedIndex(); idx >= 0 {
			if m.selected[idx] {
				delete(m.selected, idx)
			} else {
				m.selected[idx] = true
			}
		}
	case "a":
		for _, idx := range m.visible {
			m.selected[idx] = true
		}
	case "A":
		m.selected = make(map[int]bool)
	case "s":
		m.setSort(sortBySize)
		m.status = "sort: size " + sortArrow(m.sortDesc)
	case "t":
		m.setSort(sortByLastUsed)
		m.status = "sort: date " + sortArrow(m.sortDesc)
	case "p":
		m.setSort(sortByPath)
		m.status = "sort: path"
	case "h", "?":
		m.modalPhase = modalHelp
		m.status = ""
	case "/":
		m.filtering = true
		m.status = "filter: "
	case "enter":
		if idx := m.focusedIndex(); idx >= 0 {
			e, err := workspaces.RescanEntry(m.all[idx].Workspace)
			if err == nil {
				m.all[idx] = e
				m.status = "refreshed file list"
			}
		}
	case "d":
		targets := m.deleteTargets()
		if len(targets) == 0 {
			m.status = "nothing to delete"
			return m, nil
		}
		m.snapshotDeleteTargets()
		m.status = ""
		if m.opts.Yes {
			m.modalPhase = modalDeleting
			m.deleting = true
			m.deleteProgress = 0
			m.deleteCurrentHash = ""
			m.deleteResult = workspaces.RemoveResult{}
			return m, m.startDeleteCmd()
		}
		m.modalPhase = modalConfirm
	}
	return m, nil
}

func (m model) handleFilterKey(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "esc":
		m.filtering = false
		m.status = ""
	case "enter":
		m.filtering = false
		m.rebuildVisible()
		m.status = fmt.Sprintf("filter: %q (%d shown)", m.filter, len(m.visible))
	case "backspace":
		if len(m.filter) > 0 {
			m.filter = m.filter[:len(m.filter)-1]
		}
	default:
		if len(msg.Runes) > 0 && !msg.Alt {
			m.filter += string(msg.Runes)
		}
	}
	return m, nil
}

func (m model) handleConfirmModalKey(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "ctrl+c":
		m.quitting = true
		return m, tea.Quit
	case "y", "Y":
		m.modalPhase = modalDeleting
		m.deleting = true
		m.deleteProgress = 0
		m.deleteCurrentHash = ""
		m.deleteResult = workspaces.RemoveResult{}
		return m, m.startDeleteCmd()
	case "n", "N", "esc":
		m.dismissModal()
		m.status = "delete cancelled"
	}
	return m, nil
}

func (m model) handleDismissModalKey(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "ctrl+c":
		m.quitting = true
		return m, tea.Quit
	case "enter", " ", "esc", "q", "y", "n", "h", "?":
		m.dismissModal()
	}
	return m, nil
}

func (m model) handleDeleteStep(msg deleteStepDoneMsg) (tea.Model, tea.Cmd) {
	if msg.err != nil {
		m.deleting = false
		m.deleteErr = msg.err
		m.modalPhase = modalError
		return m, nil
	}

	m.deleteProgress = msg.step
	m.deleteCurrentHash = msg.hash
	m.deleteResult.Removed = msg.step
	m.deleteResult.BytesFreed += msg.freed
	if msg.backupPath != "" {
		m.deleteResult.BackupPath = msg.backupPath
	}

	if msg.step < msg.total {
		if m.opts.DryRun {
			return m, deleteDryRunStepCmd(msg.step, m.modalTargets)
		}
		return m, deleteStepCmd(msg.step, m.modalTargets, m.removeOpts())
	}
	return m, m.rescanAfterDeleteCmd()
}

func (m *model) rebuildVisible() {
	m.visible = m.visible[:0]
	for i, e := range m.all {
		if matchesFilter(e.Workspace.ProjectPath, e.Workspace.Hash, m.filter) {
			m.visible = append(m.visible, i)
		}
	}
	sortVisibleIndices(m.all, m.visible, m.sortBy, m.sortDesc)
	if m.cursor >= len(m.visible) {
		if len(m.visible) == 0 {
			m.cursor = 0
			m.listOffset = 0
		} else {
			m.cursor = len(m.visible) - 1
		}
	}
	d := computeDimensions(m.width, m.height, m.filtering)
	m.ensureCursorVisible(d.ListVisible)
}

func (m *model) ensureCursorVisible(maxVisible int) {
	if maxVisible < 1 {
		maxVisible = 1
	}
	if m.cursor < m.listOffset {
		m.listOffset = m.cursor
	}
	if m.cursor >= m.listOffset+maxVisible {
		m.listOffset = m.cursor - maxVisible + 1
	}
	maxOffset := len(m.visible) - maxVisible
	if maxOffset < 0 {
		maxOffset = 0
	}
	if m.listOffset > maxOffset {
		m.listOffset = maxOffset
	}
}

func (m model) focusedIndex() int {
	if len(m.visible) == 0 || m.cursor >= len(m.visible) {
		return -1
	}
	return m.visible[m.cursor]
}

func (m model) deleteTargets() []workspaces.Entry {
	if len(m.selected) > 0 {
		var out []workspaces.Entry
		for idx := range m.selected {
			if idx >= 0 && idx < len(m.all) {
				out = append(out, m.all[idx])
			}
		}
		return out
	}
	if idx := m.focusedIndex(); idx >= 0 {
		return []workspaces.Entry{m.all[idx]}
	}
	return nil
}

func (m model) selectedStats() (int, int64) {
	count := 0
	var bytes int64
	for idx := range m.selected {
		if idx >= 0 && idx < len(m.all) {
			count++
			bytes += m.all[idx].SizeBytes
		}
	}
	return count, bytes
}

func (m model) View() string {
	if m.quitting {
		return ""
	}
	if m.width == 0 || m.height == 0 {
		return fitViewport("loading…", 80, 1)
	}

	d := m.layout()

	leftInner := m.buildLeftInner(d)
	rightInner := m.buildRightInner(d)
	body := drawSplitPane(d.Width, d.BodyHeight, d.InnerLeft, d.InnerRight, leftInner, rightInner)

	footer := fitLineWidth(helpStyle.Render(renderFooterPlain(m)), d.Width)
	lines := append(body, footer)
	if m.filtering {
		lines = append(lines, fitLineWidth(statusStyle.Render("filter: "+m.filter+"_"), d.Width))
	}

	out := fitViewport(strings.Join(lines, "\n"), d.Width, d.Height)
	if m.modalPhase != modalNone {
		screen := strings.Split(out, "\n")
		title, content := m.buildModalContent(d.Width - 8)
		screen = overlayModal(screen, d.Width, d.Height, title, content)
		out = strings.Join(screen, "\n")
		out = fitViewport(out, d.Width, d.Height)
	}
	return out
}

func (m model) buildLeftInner(d Dimensions) []string {
	innerW := d.InnerLeft
	contentH := paneContentHeight(d.BodyHeight)
	lines := []string{fadeCell(m.sortTitle(), innerW, titleStyle)}

	if len(m.visible) == 0 {
		lines = append(lines, fadeDim("(no matches)", innerW))
		return padInnerLines(lines, contentH)
	}

	hasTop := m.listOffset > 0
	maxRows := contentH - 1
	if hasTop {
		maxRows--
	}
	remaining := len(m.visible) - m.listOffset
	hasBottom := remaining > maxRows
	if hasBottom {
		maxRows--
	}
	if maxRows < 1 {
		maxRows = 1
	}

	if hasTop {
		lines = append(lines, fadeDim(fmt.Sprintf("↑ %d above", m.listOffset), innerW))
	}
	end := m.listOffset + maxRows
	if end > len(m.visible) {
		end = len(m.visible)
	}
	for vi := m.listOffset; vi < end; vi++ {
		idx := m.visible[vi]
		e := m.all[idx]
		lines = append(lines, workspaceRow(
			innerW,
			vi == m.cursor,
			m.selected[idx],
			projectLabel(e.Workspace.ProjectPath, e.MissingProj),
			formatBytes(e.SizeBytes),
		))
	}
	below := len(m.visible) - end
	if below > 0 {
		lines = append(lines, fadeDim(fmt.Sprintf("↓ %d below", below), innerW))
	}
	return padInnerLines(lines, contentH)
}

func (m model) buildRightInner(d Dimensions) []string {
	innerW := d.InnerRight
	idx := m.focusedIndex()
	var all []string
	all = append(all, fadeCell("Details", innerW, titleStyle))
	if idx < 0 {
		all = append(all, fadeDim("select a workspace", innerW))
	} else {
		e := m.all[idx]
		all = append(all, fadeLabelValue("Project:  ", projectLabel(e.Workspace.ProjectPath, e.MissingProj), innerW, lipgloss.NewStyle()))
		all = append(all, fadeLabelValue("Hash:     ", e.Workspace.Hash, innerW, lipgloss.NewStyle()))
		all = append(all, fadeLabelValue("Size:     ", fmt.Sprintf("%s · %d files", formatBytes(e.SizeBytes), e.FileCount), innerW, lipgloss.NewStyle()))
		all = append(all, fadeLabelValue("Created:  ", formatDate(e.CreatedAt), innerW, lipgloss.NewStyle()))
		all = append(all, fadeLabelValue("Last used:", formatDate(e.LastUsedAt), innerW, lipgloss.NewStyle()))
		exists := "yes"
		valStyle := lipgloss.NewStyle()
		if e.MissingProj {
			exists = "no"
			valStyle = warnStyle
		}
		all = append(all, fadeLabelValue("Project exists: ", exists, innerW, valStyle))
		all = append(all, fadeCell("Files", innerW, titleStyle))
		for _, f := range e.Files {
			all = append(all, fileRow(f.Name, formatBytes(f.SizeBytes), innerW))
		}
		if e.FilesTotal > len(e.Files) {
			all = append(all, fadeDim(fmt.Sprintf("+ %d more…", e.FilesTotal-len(e.Files)), innerW))
		}
	}

	contentH := paneContentHeight(d.BodyHeight)
	lines := []string{all[0]}
	scrollable := all[1:]
	maxShow := contentH - 1
	if len(scrollable) > maxShow {
		show := maxShow - 1
		if show < 1 {
			show = 1
		}
		lines = append(lines, scrollable[:show]...)
		below := len(scrollable) - show
		lines = append(lines, fadeDim(fmt.Sprintf("↓ %d below", below), innerW))
	} else {
		lines = append(lines, scrollable...)
	}
	return padInnerLines(lines, contentH)
}

func padInnerLines(lines []string, height int) []string {
	for len(lines) < height {
		lines = append(lines, "")
	}
	if len(lines) > height {
		lines = lines[:height]
	}
	return lines
}

// RenderViewForTest renders one frame at a fixed terminal size (unit tests).
func RenderViewForTest(entries []workspaces.Entry, width, height int) string {
	initStyles()
	m := newModel(entries, Options{})
	m.width = width
	m.height = height
	return m.View()
}

// NewModelForTest creates a browse model for unit tests.
func NewModelForTest(entries []workspaces.Entry, opts Options) model {
	initStyles()
	return newModel(entries, opts)
}

// SetSizeForTest sets terminal dimensions on a model.
func (m *model) SetSizeForTest(width, height int) {
	m.width = width
	m.height = height
}

// SetModalConfirmForTest opens the delete confirmation modal with preset targets.
func (m *model) SetModalConfirmForTest(targets []workspaces.Entry) {
	m.modalPhase = modalConfirm
	m.modalTargets = append([]workspaces.Entry(nil), targets...)
	m.deleteTotal = len(m.modalTargets)
}

// ViewForTest renders the model view (unit tests).
func (m model) ViewForTest() string {
	return m.View()
}

func renderFooterPlain(m model) string {
	count, bytes := m.selectedStats()
	help := "j/k pgup/pgdn  s/t/p  space  a/A  /  d  h  q"
	if m.modalPhase == modalConfirm {
		help = "y confirm   n cancel"
	} else if m.modalPhase == modalDone || m.modalPhase == modalError {
		help = "enter continue"
	} else if m.modalPhase == modalHelp {
		help = "esc close"
	} else if m.modalPhase == modalDeleting {
		help = "please wait…"
	}
	line := selectedSummary(count, bytes) + " │ " + help
	if m.status != "" && m.modalPhase == modalNone {
		line = m.status + " │ " + help
	}
	return line
}

func renderFooter(m model, maxWidth int) string {
	return helpStyle.Render(truncateWidth(renderFooterPlain(m), maxWidth))
}

// PrintNonTTYTable lists workspaces when stdout is not a TTY.
func PrintNonTTYTable(entries []workspaces.Entry) {
	fmt.Fprintln(os.Stdout, "PROJECT\tHASH\tSIZE\tLAST_USED\tMISSING")
	for _, e := range entries {
		proj := projectLabel(e.Workspace.ProjectPath, e.MissingProj)
		missing := "no"
		if e.MissingProj {
			missing = "yes"
		}
		fmt.Fprintf(os.Stdout, "%s\t%s\t%s\t%s\t%s\n",
			proj, shortHash(e.Workspace.Hash), formatBytes(e.SizeBytes),
			formatDate(e.LastUsedAt), missing)
	}
	fmt.Fprintln(os.Stderr, "hint: run in a terminal for interactive browse (ccb browse)")
}
