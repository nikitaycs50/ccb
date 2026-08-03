package clean

import (
	"fmt"
	"os"
	"time"

	"github.com/nikitaycs50/ccb/internal/age"
	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/logx"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/prompt"
	"github.com/nikitaycs50/ccb/internal/ui"
)

// Options configures clean.
type Options struct {
	UserDir       string
	OutputDir     string
	OlderThan     string
	MissingOnly   bool
	BackupFirst   bool
	Yes           bool
	DryRun        bool
	Verbose       bool
}

// Result summarizes clean.
type Result struct {
	Removed    int
	BytesFreed int64
	BackupPath string
}

type candidate struct {
	ws       paths.Workspace
	lastUsed time.Time
	size     int64
	missing  bool
}

// Run removes stale workspace storage directories.
func Run(opts Options) (*Result, error) {
	if opts.OlderThan == "" {
		return nil, fmt.Errorf("--older-than is required (e.g. 6m, 180d)")
	}
	cutoff, err := age.ParseOlderThan(opts.OlderThan)
	if err != nil {
		return nil, err
	}

	userDir := opts.UserDir
	if userDir == "" {
		userDir, err = paths.DefaultUserDir()
		if err != nil {
			return nil, err
		}
	}
	if err := logx.Init(opts.OutputDir, opts.Verbose); err != nil {
		return nil, err
	}

	layout, err := paths.Discover(userDir)
	if err != nil {
		return nil, err
	}

	var candidates []candidate

	for _, ws := range layout.Workspaces {
		info, err := paths.LastUsedTime(ws)
		if err != nil {
			continue
		}
		lastUsed := info.ModTime()
		dirSize, _ := paths.DirSize(ws.Dir)
		missing := ws.ProjectPath != "" && !pathExists(ws.ProjectPath)

		older := lastUsed.Before(cutoff)
		include := older
		if opts.MissingOnly && missing {
			include = true
		} else if opts.MissingOnly && !missing && !older {
			include = false
		}

		if include {
			candidates = append(candidates, candidate{ws: ws, lastUsed: lastUsed, size: dirSize, missing: missing})
		}
	}

	if len(candidates) == 0 {
		fmt.Println(ui.Hint("No workspace storage candidates matched criteria"))
		return &Result{}, nil
	}

	fmt.Fprintln(os.Stderr, ui.Title("Clean candidates:"))
	var totalSize int64
	for _, c := range candidates {
		proj := c.ws.ProjectPath
		if c.missing {
			proj = "(missing) " + proj
		}
		if proj == "" {
			proj = "(unknown)"
		}
		fmt.Fprintf(os.Stderr, "  %s  last=%s  size=%d  backup=%v\n",
			proj, c.lastUsed.Format("2006-01-02"), c.size, opts.BackupFirst)
		totalSize += c.size
	}
	fmt.Fprintf(os.Stderr, "%s ~%d bytes\n", ui.Label("Total reclaimable:"), totalSize)

	if !opts.BackupFirst {
		ok, err := prompt.ConfirmRequired("Delete WITHOUT backup-first — type y to confirm")
		if err != nil || !ok {
			return nil, fmt.Errorf("clean cancelled")
		}
	} else {
		ok, err := prompt.Confirm("Proceed with clean?", opts.Yes)
		if err != nil || !ok {
			return nil, fmt.Errorf("clean cancelled")
		}
	}

	if opts.DryRun {
		fmt.Println(ui.Hint("dry-run: no changes"))
		return &Result{Removed: len(candidates), BytesFreed: totalSize}, nil
	}

	var backupPath string
	if opts.BackupFirst {
		// Single zip with all candidates — backup each workspace via temp combined run
		if err := os.MkdirAll(opts.OutputDir, 0o755); err != nil {
			return nil, err
		}
		// Backup all candidates in one zip by backing up full set filtered — use workspace-only backups merged
		// Simpler: one zip per clean batch using custom backup
		res, err := backupCleanBatch(opts, candidates)
		if err != nil {
			return nil, err
		}
		backupPath = res
	}

	removed := 0
	var freed int64
	for i, c := range candidates {
		fmt.Fprintf(os.Stderr, "%s [%d/%d] removing %s\n", ui.Dim(""), i+1, len(candidates), ui.Value(c.ws.Hash))
		if err := os.RemoveAll(c.ws.Dir); err != nil {
			return nil, fmt.Errorf("remove %s: %w", c.ws.Dir, err)
		}
		removed++
		freed += c.size
	}

	fmt.Printf("\n%s\n  %s %d workspaces\n  %s %d bytes\n",
		ui.Success("Clean complete"),
		ui.Label("removed:"), removed,
		ui.Label("reclaimed:"), freed)
	if backupPath != "" {
		fmt.Printf("  %s %s\n", ui.Label("backup:"), ui.Path(backupPath))
	}

	return &Result{Removed: removed, BytesFreed: freed, BackupPath: backupPath}, nil
}

func backupCleanBatch(opts Options, candidates []candidate) (string, error) {
	// For each candidate, run workspace-only backup into same output with unique names
	// Plan prefers single ccb-clean-<ts>.zip — build by running backup with workspace filter sequentially
	// and merging is complex; instead run one backup per hash then note last path, OR use a dedicated zip.
	// Implement: backup all workspaces one-by-one into ccb-clean-<ts> dir, return last zip path summary.
	ts := time.Now().Format("20060102-150405")
	var lastZip string
	for _, c := range candidates {
		res, err := backup.Run(backup.Options{
			OutputDir:   opts.OutputDir,
			UserDir:     opts.UserDir,
			Workspace:   c.ws.Hash,
			Yes:         true,
			ZipBasename: fmt.Sprintf("ccb-clean-%s-%s", ts, c.ws.Hash[:8]),
		})
		if err != nil {
			return "", err
		}
		lastZip = res.ZipPath
	}
	if len(candidates) > 1 {
		fmt.Fprintf(os.Stderr, "note: %d workspace backup zips written to %s (latest: %s)\n",
			len(candidates), opts.OutputDir, lastZip)
	}
	return lastZip, nil
}

func pathExists(p string) bool {
	_, err := os.Stat(p)
	return err == nil
}
