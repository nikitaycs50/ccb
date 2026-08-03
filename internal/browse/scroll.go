package browse

import "github.com/nikitaycs50/ccb/internal/workspaces"

// paneContentHeight is the number of inner text lines inside a bordered pane.
func paneContentHeight(bodyHeight int) int {
	if bodyHeight < 3 {
		return 1
	}
	return bodyHeight - 2
}

func (m *model) pageUp() {
	if len(m.visible) == 0 {
		return
	}
	d := m.layout()
	page := d.ListVisible
	if page < 1 {
		page = 1
	}
	m.cursor -= page
	if m.cursor < 0 {
		m.cursor = 0
	}
	m.listOffset -= page
	if m.listOffset < 0 {
		m.listOffset = 0
	}
	m.ensureCursorVisible(d.ListVisible)
}

func (m *model) pageDown() {
	if len(m.visible) == 0 {
		return
	}
	d := m.layout()
	page := d.ListVisible
	if page < 1 {
		page = 1
	}
	m.cursor += page
	if m.cursor >= len(m.visible) {
		m.cursor = len(m.visible) - 1
	}
	m.listOffset += page
	m.ensureCursorVisible(d.ListVisible)
}

func (m model) layout() Dimensions {
	return computeDimensions(m.width, m.height, m.filtering)
}

// PageScrollForTest simulates pgup/pgdown on a list for unit tests.
func PageScrollForTest(entries []workspaces.Entry, width, height, startCursor int, key string) (listOffset, cursor int) {
	m := newModel(entries, Options{})
	m.width = width
	m.height = height
	m.cursor = startCursor
	m.listOffset = 0
	m.ensureCursorVisible(m.layout().ListVisible)
	switch key {
	case "pgdown":
		m.pageDown()
	case "pgup":
		m.pageUp()
	}
	return m.listOffset, m.cursor
}
