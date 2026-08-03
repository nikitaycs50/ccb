package browse

import (
	"sort"
	"strings"

	"github.com/nikitaycs50/ccb/internal/workspaces"
)

type sortField int

const (
	sortByPath sortField = iota
	sortBySize
	sortByLastUsed
)

func sortVisibleIndices(all []workspaces.Entry, visible []int, field sortField, desc bool) {
	sort.Slice(visible, func(i, j int) bool {
		ei := all[visible[i]]
		ej := all[visible[j]]
		var less bool
		switch field {
		case sortBySize:
			if ei.SizeBytes == ej.SizeBytes {
				less = strings.ToLower(ei.Workspace.Hash) < strings.ToLower(ej.Workspace.Hash)
			} else {
				less = ei.SizeBytes < ej.SizeBytes
			}
		case sortByLastUsed:
			if ei.LastUsedAt.Equal(ej.LastUsedAt) {
				less = strings.ToLower(ei.Workspace.Hash) < strings.ToLower(ej.Workspace.Hash)
			} else {
				less = ei.LastUsedAt.Before(ej.LastUsedAt)
			}
		default:
			pi := strings.ToLower(projectLabel(ei.Workspace.ProjectPath, ei.MissingProj))
			pj := strings.ToLower(projectLabel(ej.Workspace.ProjectPath, ej.MissingProj))
			if pi == pj {
				less = strings.ToLower(ei.Workspace.Hash) < strings.ToLower(ej.Workspace.Hash)
			} else {
				less = pi < pj
			}
			desc = false
		}
		if desc {
			return !less
		}
		return less
	})
}

func (m model) sortTitle() string {
	switch m.sortBy {
	case sortBySize:
		return "Workspaces · size " + sortArrow(m.sortDesc)
	case sortByLastUsed:
		return "Workspaces · date " + sortArrow(m.sortDesc)
	default:
		return "Workspaces"
	}
}

func sortArrow(desc bool) string {
	if desc {
		return "↓"
	}
	return "↑"
}

func (m *model) setSort(field sortField) {
	var focusHash string
	if idx := m.focusedIndex(); idx >= 0 {
		focusHash = m.all[idx].Workspace.Hash
	}
	if m.sortBy == field && field != sortByPath {
		m.sortDesc = !m.sortDesc
	} else if field == sortByPath {
		m.sortBy = sortByPath
		m.sortDesc = false
	} else {
		m.sortBy = field
		m.sortDesc = true
	}
	m.rebuildVisible()
	if focusHash != "" {
		for i, idx := range m.visible {
			if m.all[idx].Workspace.Hash == focusHash {
				m.cursor = i
				m.ensureCursorVisible(m.layout().ListVisible)
				return
			}
		}
	}
	m.cursor = 0
	m.listOffset = 0
}

// SortVisibleForTest exposes visible index ordering for unit tests.
func SortVisibleForTest(all []workspaces.Entry, field string, desc bool) []int {
	visible := make([]int, len(all))
	for i := range all {
		visible[i] = i
	}
	var sf sortField
	switch field {
	case "size":
		sf = sortBySize
	case "date":
		sf = sortByLastUsed
	default:
		sf = sortByPath
	}
	sortVisibleIndices(all, visible, sf, desc)
	return visible
}
