package workspaces

import (
	"fmt"
	"os"
	"time"

	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/prompt"
	"github.com/nikitaycs50/ccb/internal/ui"
)

const listFilesLimit = 50

// Entry describes one live workspaceStorage folder with stats.
type Entry struct {
	Workspace   paths.Workspace
	SizeBytes   int64
	FileCount   int
	CreatedAt   time.Time
	LastUsedAt  time.Time
	MissingProj bool
	Files       []paths.FileEntry
	FilesTotal  int
}

// RemoveOptions configures workspace deletion.
type RemoveOptions struct {
	OutputDir   string
	UserDir     string
	BackupFirst bool
	Yes         bool
	DryRun      bool
	SkipPrompt  bool // caller already confirmed (e.g. TUI)
	Quiet       bool // suppress stderr progress (TUI)
}

// RemoveResult summarizes deletion.
type RemoveResult struct {
	Removed    int
	BytesFreed int64
	BackupPath string
}

// Scan discovers all workspace storage entries under userDir with stats.
func Scan(userDir string) ([]Entry, error) {
	layout, err := paths.Discover(userDir)
	if err != nil {
		return nil, err
	}
	var entries []Entry
	for _, ws := range layout.Workspaces {
		e, err := statEntry(ws)
		if err != nil {
			continue
		}
		entries = append(entries, e)
	}
	return entries, nil
}

// RescanEntry reloads stats and file list for one workspace folder.
func RescanEntry(ws paths.Workspace) (Entry, error) {
	return statEntry(ws)
}

func statEntry(ws paths.Workspace) (Entry, error) {
	size, err := paths.DirSize(ws.Dir)
	if err != nil {
		return Entry{}, err
	}
	created, err := paths.DirCreatedTime(ws.Dir)
	if err != nil {
		return Entry{}, err
	}
	lastUsed, err := paths.MaxModTime(ws.Dir)
	if err != nil {
		return Entry{}, err
	}
	files, total, err := paths.ListFiles(ws.Dir, listFilesLimit)
	if err != nil {
		return Entry{}, err
	}
	missing := ws.ProjectPath != "" && !pathExists(ws.ProjectPath)
	return Entry{
		Workspace:   ws,
		SizeBytes:   size,
		FileCount:   total,
		CreatedAt:   created,
		LastUsedAt:  lastUsed,
		MissingProj: missing,
		Files:       files,
		FilesTotal:  total,
	}, nil
}

// Remove deletes workspace directories with optional backup-first safeguards.
func Remove(entries []Entry, opts RemoveOptions) (*RemoveResult, error) {
	if len(entries) == 0 {
		return &RemoveResult{}, nil
	}

	var totalSize int64
	for _, e := range entries {
		totalSize += e.SizeBytes
	}

	if !opts.SkipPrompt {
		if !opts.BackupFirst {
			ok, err := prompt.ConfirmRequired("Delete WITHOUT backup-first — type y to confirm")
			if err != nil || !ok {
				return nil, fmt.Errorf("delete cancelled")
			}
		} else if !opts.DryRun {
			ok, err := prompt.Confirm("Proceed with delete?", opts.Yes)
			if err != nil || !ok {
				return nil, fmt.Errorf("delete cancelled")
			}
		}
	}

	if opts.DryRun {
		return &RemoveResult{Removed: len(entries), BytesFreed: totalSize}, nil
	}

	removed := 0
	var freed int64
	var backupPath string
	for i, e := range entries {
		if !opts.Quiet {
			fmt.Fprintf(os.Stderr, "%s [%d/%d] removing %s\n", ui.Dim(""), i+1, len(entries), ui.Value(e.Workspace.Hash))
		}
		n, bp, err := removeOne(e, opts)
		if err != nil {
			return nil, err
		}
		if bp != "" {
			backupPath = bp
		}
		removed++
		freed += n
	}
	if !opts.Quiet && opts.BackupFirst && len(entries) > 1 && backupPath != "" {
		fmt.Fprintf(os.Stderr, "note: %d workspace backup zips written to %s (latest: %s)\n",
			len(entries), opts.OutputDir, backupPath)
	}

	return &RemoveResult{Removed: removed, BytesFreed: freed, BackupPath: backupPath}, nil
}

// RemoveOne deletes a single workspace entry with optional backup-first.
func RemoveOne(e Entry, opts RemoveOptions) (freed int64, backupPath string, err error) {
	return removeOne(e, opts)
}

func removeOne(e Entry, opts RemoveOptions) (freed int64, backupPath string, err error) {
	if opts.DryRun {
		return e.SizeBytes, "", nil
	}

	if opts.BackupFirst {
		if err := os.MkdirAll(opts.OutputDir, 0o755); err != nil {
			return 0, "", err
		}
		ts := time.Now().Format("20060102-150405")
		res, err := backup.Run(backup.Options{
			OutputDir:   opts.OutputDir,
			UserDir:     opts.UserDir,
			Workspace:   e.Workspace.Hash,
			Yes:         true,
			ZipBasename: fmt.Sprintf("ccb-clean-%s-%s", ts, e.Workspace.Hash[:8]),
		})
		if err != nil {
			return 0, "", err
		}
		backupPath = res.ZipPath
	}

	if err := os.RemoveAll(e.Workspace.Dir); err != nil {
		return 0, backupPath, fmt.Errorf("remove %s: %w", e.Workspace.Dir, err)
	}
	return e.SizeBytes, backupPath, nil
}

func pathExists(p string) bool {
	_, err := os.Stat(p)
	return err == nil
}
