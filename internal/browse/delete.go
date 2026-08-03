package browse

import (
	"fmt"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

type deleteStepDoneMsg struct {
	step       int
	total      int
	hash       string
	freed      int64
	backupPath string
	err        error
}

type rescanDoneMsg struct {
	entries []workspaces.Entry
	err     error
}

func (m model) removeOpts() workspaces.RemoveOptions {
	return workspaces.RemoveOptions{
		OutputDir:   m.opts.OutputDir,
		UserDir:     m.opts.UserDir,
		BackupFirst: m.opts.BackupFirst,
		Yes:         true,
		DryRun:      m.opts.DryRun,
		SkipPrompt:  true,
		Quiet:       true,
	}
}

func (m model) startDeleteCmd() tea.Cmd {
	if m.opts.DryRun {
		return deleteDryRunStepCmd(0, m.modalTargets)
	}
	return deleteStepCmd(0, m.modalTargets, m.removeOpts())
}

func deleteDryRunStepCmd(step int, targets []workspaces.Entry) tea.Cmd {
	return func() tea.Msg {
		if step >= len(targets) {
			var total int64
			for _, e := range targets {
				total += e.SizeBytes
			}
			hash := ""
			if len(targets) > 0 {
				hash = targets[len(targets)-1].Workspace.Hash
			}
			return deleteStepDoneMsg{
				step:  len(targets),
				total: len(targets),
				hash:  hash,
				freed: total,
			}
		}
		e := targets[step]
		return deleteStepDoneMsg{
			step:  step + 1,
			total: len(targets),
			hash:  e.Workspace.Hash,
			freed: e.SizeBytes,
		}
	}
}

func deleteStepCmd(step int, targets []workspaces.Entry, opts workspaces.RemoveOptions) tea.Cmd {
	return func() tea.Msg {
		if step >= len(targets) {
			return deleteStepDoneMsg{step: len(targets), total: len(targets)}
		}
		e := targets[step]
		freed, backupPath, err := workspaces.RemoveOne(e, opts)
		if err != nil {
			return deleteStepDoneMsg{
				step:  step,
				total: len(targets),
				hash:  e.Workspace.Hash,
				err:   err,
			}
		}
		return deleteStepDoneMsg{
			step:       step + 1,
			total:      len(targets),
			hash:       e.Workspace.Hash,
			freed:      freed,
			backupPath: backupPath,
		}
	}
}

func (m model) rescanAfterDeleteCmd() tea.Cmd {
	userDir := m.opts.UserDir
	missingOnly := m.opts.MissingOnly
	return func() tea.Msg {
		entries, err := workspaces.Scan(userDir)
		if err != nil {
			return rescanDoneMsg{err: err}
		}
		if missingOnly {
			entries = filterMissing(entries)
		}
		return rescanDoneMsg{entries: entries}
	}
}

func (m *model) applyRescan(msg rescanDoneMsg) {
	if msg.err != nil {
		m.deleteErr = msg.err
		m.modalPhase = modalError
		m.fallbackRemoveDeleted()
		return
	}
	m.all = msg.entries
	m.selected = make(map[int]bool)
	m.rebuildVisible()
	m.modalPhase = modalDone
	if m.opts.DryRun {
		m.status = fmt.Sprintf("dry-run: would remove %d workspace(s), reclaim %s",
			m.deleteResult.Removed, formatBytes(m.deleteResult.BytesFreed))
	} else {
		m.status = fmt.Sprintf("removed %d workspace(s), reclaimed %s",
			m.deleteResult.Removed, formatBytes(m.deleteResult.BytesFreed))
	}
}

func (m *model) fallbackRemoveDeleted() {
	hashes := make(map[string]bool, len(m.modalTargets))
	for _, e := range m.modalTargets {
		hashes[e.Workspace.Hash] = true
	}
	var kept []workspaces.Entry
	for _, e := range m.all {
		if !hashes[e.Workspace.Hash] {
			kept = append(kept, e)
		}
	}
	m.all = kept
	m.selected = make(map[int]bool)
	m.rebuildVisible()
}

func (m *model) dismissModal() {
	m.modalPhase = modalNone
	m.modalTargets = nil
	m.deleting = false
	m.deleteProgress = 0
	m.deleteCurrentHash = ""
	m.deleteErr = nil
}

func (m *model) snapshotDeleteTargets() {
	targets := m.deleteTargets()
	m.modalTargets = append([]workspaces.Entry(nil), targets...)
	m.deleteTotal = len(m.modalTargets)
}
