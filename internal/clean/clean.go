package clean

import (
	"fmt"
	"os"

	"github.com/nikitaycs50/ccb/internal/age"
	"github.com/nikitaycs50/ccb/internal/logx"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/ui"
	"github.com/nikitaycs50/ccb/internal/workspaces"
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

	all, err := workspaces.Scan(userDir)
	if err != nil {
		return nil, err
	}

	var candidates []workspaces.Entry
	for _, e := range all {
		info, err := paths.LastUsedTime(e.Workspace)
		if err != nil {
			continue
		}
		lastUsed := info.ModTime()
		older := lastUsed.Before(cutoff)
		include := older
		if opts.MissingOnly && e.MissingProj {
			include = true
		} else if opts.MissingOnly && !e.MissingProj && !older {
			include = false
		}
		if include {
			candidates = append(candidates, e)
		}
	}

	if len(candidates) == 0 {
		fmt.Println(ui.Hint("No workspace storage candidates matched criteria"))
		return &Result{}, nil
	}

	fmt.Fprintln(os.Stderr, ui.Title("Clean candidates:"))
	var totalSize int64
	for _, c := range candidates {
		proj := c.Workspace.ProjectPath
		if c.MissingProj {
			proj = "(missing) " + proj
		}
		if proj == "" {
			proj = "(unknown)"
		}
		info, _ := paths.LastUsedTime(c.Workspace)
		last := c.LastUsedAt
		if info != nil {
			last = info.ModTime()
		}
		fmt.Fprintf(os.Stderr, "  %s  last=%s  size=%d  backup=%v\n",
			proj, last.Format("2006-01-02"), c.SizeBytes, opts.BackupFirst)
		totalSize += c.SizeBytes
	}
	fmt.Fprintf(os.Stderr, "%s ~%d bytes\n", ui.Label("Total reclaimable:"), totalSize)

	res, err := workspaces.Remove(candidates, workspaces.RemoveOptions{
		OutputDir:   opts.OutputDir,
		UserDir:     userDir,
		BackupFirst: opts.BackupFirst,
		Yes:         opts.Yes,
		DryRun:      opts.DryRun,
	})
	if err != nil {
		return nil, err
	}

	if opts.DryRun {
		fmt.Println(ui.Hint("dry-run: no changes"))
		return &Result{Removed: res.Removed, BytesFreed: res.BytesFreed}, nil
	}

	fmt.Printf("\n%s\n  %s %d workspaces\n  %s %d bytes\n",
		ui.Success("Clean complete"),
		ui.Label("removed:"), res.Removed,
		ui.Label("reclaimed:"), res.BytesFreed)
	if res.BackupPath != "" {
		fmt.Printf("  %s %s\n", ui.Label("backup:"), ui.Path(res.BackupPath))
	}

	return &Result{Removed: res.Removed, BytesFreed: res.BytesFreed, BackupPath: res.BackupPath}, nil
}
