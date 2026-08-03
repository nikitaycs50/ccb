package backup

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/nikitaycs50/ccb/internal/archive"
	"github.com/nikitaycs50/ccb/internal/detect"
	"github.com/nikitaycs50/ccb/internal/logx"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/progress"
	"github.com/nikitaycs50/ccb/internal/prompt"
	"github.com/nikitaycs50/ccb/internal/reveal"
	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/sqlitebak"
	"github.com/nikitaycs50/ccb/internal/ui"
)

// Options configures a backup run.
type Options struct {
	OutputDir    string
	UserDir      string // empty = default detected
	Workspace    string
	GlobalOnly   bool
	Yes          bool
	DryRun       bool
	Verbose      bool
	ZipBasename  string // optional override for zip filename stem
	SkipMissing  bool   // skip missing DBs instead of failing (safety backups)
	Reveal       bool   // macOS: reveal zip in Finder after backup (no prompt)
	NoReveal     bool   // skip Finder reveal prompt
}

// Result summarizes a completed backup.
type Result struct {
	ZipPath    string
	SHA256     string
	FileCount  int
	TotalBytes int64
}

// Run executes backup.
func Run(opts Options) (*Result, error) {
	userDir := opts.UserDir
	if userDir == "" {
		var err error
		userDir, err = paths.DefaultUserDir()
		if err != nil {
			return nil, err
		}
	}
	if opts.DryRun {
		if err := logx.Init("", opts.Verbose); err != nil {
			return nil, err
		}
	} else if err := logx.Init(opts.OutputDir, opts.Verbose); err != nil {
		return nil, err
	}

	layout, err := paths.Discover(userDir)
	if err != nil {
		return nil, err
	}

	includeGlobal := !opts.GlobalOnly && opts.Workspace == ""
	if opts.GlobalOnly {
		includeGlobal = true
	}
	if opts.Workspace != "" {
		includeGlobal = false
	}

	var workspaces []paths.Workspace
	if !opts.GlobalOnly {
		if opts.Workspace != "" {
			workspaces, err = paths.MatchWorkspace(layout.Workspaces, opts.Workspace)
			if err != nil {
				return nil, err
			}
		} else {
			workspaces = layout.Workspaces
		}
	}

	if detect.IsRunning() {
		fmt.Fprintln(os.Stderr, ui.Warning("Cursor is running — using SQLite online backup for consistency (closing Cursor is recommended)"))
	}

	// Validate sources
	if includeGlobal {
		if _, err := os.Stat(layout.GlobalDB); err != nil {
			if opts.SkipMissing {
				includeGlobal = false
			} else {
				return nil, fmt.Errorf("global database not found: %s", layout.GlobalDB)
			}
		} else if err := schema.Validate(layout.GlobalDB, true); err != nil {
			return nil, err
		}
	}
	var validWorkspaces []paths.Workspace
	var skipped int
	for _, ws := range workspaces {
		label := ws.Hash
		if len(label) > 12 {
			label = label[:12] + "…"
		}
		if ws.ProjectPath != "" {
			label = fmt.Sprintf("%s (%s)", label, ws.ProjectPath)
		}
		if _, err := os.Stat(ws.DBPath); err != nil {
			if opts.SkipMissing || opts.Workspace == "" {
				fmt.Fprintln(os.Stderr, ui.Warning(fmt.Sprintf("skipping workspace %s: database file missing", label)))
				skipped++
				continue
			}
			return nil, fmt.Errorf("workspace %s: database file not found", label)
		}
		if err := schema.Validate(ws.DBPath, false); err != nil {
			// Incomplete/old workspaces (e.g. missing cursorDiskKV) are skippable during full backup
			if opts.Workspace == "" {
				fmt.Fprintln(os.Stderr, ui.Warning(fmt.Sprintf("skipping workspace %s: %v", label, err)))
				skipped++
				continue
			}
			return nil, fmt.Errorf("workspace %s: %w\n  tip: old/idle workspaces may lack cursorDiskKV — omit -w to skip them, or use --global-only", label, err)
		}
		validWorkspaces = append(validWorkspaces, ws)
	}
	workspaces = validWorkspaces
	if skipped > 0 {
		fmt.Fprintf(os.Stderr, "%s skipped %d incomplete workspace(s); continuing with the rest\n",
			ui.Hint("note:"), skipped)
	}

	totalSteps := 0
	if includeGlobal {
		totalSteps++
	}
	totalSteps += len(workspaces)
	if totalSteps == 0 {
		return nil, fmt.Errorf("nothing to backup")
	}

	var totalBytes int64
	var trackerBytes int64
	if includeGlobal {
		sz := paths.FileSize(layout.GlobalDB)
		totalBytes += sz
		trackerBytes += sz
	}
	for _, ws := range workspaces {
		sz := paths.FileSize(ws.DBPath)
		totalBytes += sz
		trackerBytes += sz
		if _, err := os.Stat(ws.JSONPath); err == nil {
			totalBytes += paths.FileSize(ws.JSONPath)
		}
	}

	if err := os.MkdirAll(opts.OutputDir, 0o755); err != nil {
		return nil, err
	}
	host, _ := os.Hostname()
	zipName := opts.ZipBasename
	if zipName == "" {
		zipName = fmt.Sprintf("ccb-%s-%s.zip", host, time.Now().Format("20060102-150405"))
	}
	if !strings.HasSuffix(zipName, ".zip") {
		zipName += ".zip"
	}
	zipPath := filepath.Join(opts.OutputDir, zipName)

	if _, err := os.Stat(zipPath); err == nil {
		var oerr error
		zipPath, oerr = prompt.OverwriteChoice(zipPath, opts.Yes)
		if oerr != nil {
			return nil, oerr
		}
	}

	fmt.Fprintf(os.Stderr, "%s\n  %s %d\n  %s %s\n  %s %s\n",
		ui.Title("Backup plan:"),
		ui.Label("databases:"), totalSteps,
		ui.Label("approx size:"), humanBytes(totalBytes),
		ui.Label("destination:"), ui.Path(zipPath))

	ok, err := prompt.Confirm("Proceed with backup?", opts.Yes)
	if err != nil || !ok {
		if err != nil {
			return nil, err
		}
		return nil, fmt.Errorf("backup cancelled")
	}

	if opts.DryRun {
		fmt.Println(ui.Hint("dry-run: no files written"))
		return &Result{ZipPath: zipPath, FileCount: totalSteps, TotalBytes: totalBytes}, nil
	}

	tmpDir, err := os.MkdirTemp("", "ccb-backup-*")
	if err != nil {
		return nil, err
	}
	defer os.RemoveAll(tmpDir)

	manifest := archive.NewManifest()
	files := map[string]string{}
	step := 0
	tracker := progress.NewTracker(trackerBytes, totalSteps)

	if includeGlobal {
		step++
		expect := paths.FileSize(layout.GlobalDB)
		tracker.BeginFile(step, "global state.vscdb", expect)
		dest := filepath.Join(tmpDir, "global-state.vscdb")
		if err := snapshotWithProgress(layout.GlobalDB, dest, tracker); err != nil {
			return nil, err
		}
		sha, size, err := hashWithProgress(dest, tracker)
		if err != nil {
			return nil, err
		}
		manifest.Global = &archive.GlobalEntry{SizeBytes: size, SHA256: sha}
		files[archive.GlobalDBZipPath] = dest
		tracker.FinishFile()
	}

	for _, ws := range workspaces {
		step++
		label := ws.Hash
		if len(label) > 12 {
			label = label[:12] + "…"
		}
		if ws.ProjectPath != "" {
			label = fmt.Sprintf("%s (%s)", label, filepath.Base(ws.ProjectPath))
		}
		expect := paths.FileSize(ws.DBPath)
		tracker.BeginFile(step, "workspace "+label, expect)
		dest := filepath.Join(tmpDir, ws.Hash+"-state.vscdb")
		if err := snapshotWithProgress(ws.DBPath, dest, tracker); err != nil {
			return nil, err
		}
		sha, size, err := hashWithProgress(dest, tracker)
		if err != nil {
			return nil, err
		}
		manifest.Workspaces = append(manifest.Workspaces, archive.WorkspaceEntry{
			Hash:        ws.Hash,
			ProjectPath: ws.ProjectPath,
			SizeBytes:   size,
			SHA256:      sha,
		})
		files[archive.WorkspaceDBZipPath(ws.Hash)] = dest
		if _, err := os.Stat(ws.JSONPath); err == nil {
			files[archive.WorkspaceJSONZipPath(ws.Hash)] = ws.JSONPath
		}
		tracker.FinishFile()
	}

	if err := archive.WriteZip(zipPath, manifest, files); err != nil {
		_ = os.Remove(zipPath)
		return nil, err
	}
	if err := archive.VerifyZipIntegrity(zipPath); err != nil {
		_ = os.Remove(zipPath)
		return nil, fmt.Errorf("zip integrity check failed: %w", err)
	}
	zipSHA, err := archive.ZipSHA256(zipPath)
	if err != nil {
		return nil, err
	}

	fmt.Printf("\n%s\n  %s %d\n  %s %s\n  %s %s\n  %s %s\n",
		ui.Success("Backup complete"),
		ui.Label("files:"), totalSteps,
		ui.Label("size:"), "~"+humanBytes(totalBytes),
		ui.Label("zip:"), ui.Path(zipPath),
		ui.Label("sha256:"), ui.Value(zipSHA))

	if !opts.NoReveal {
		if err := reveal.OfferAfterBackup(zipPath, opts.Yes, opts.Reveal, opts.DryRun); err != nil {
			return nil, err
		}
	}

	return &Result{
		ZipPath:    zipPath,
		SHA256:     zipSHA,
		FileCount:  totalSteps,
		TotalBytes: totalBytes,
	}, nil
}

func snapshotWithProgress(src, dest string, tracker *progress.Tracker) error {
	return sqlitebak.SnapshotWithProgress(src, dest, func(written int64) {
		tracker.SetFileWritten(written)
	})
}

func hashWithProgress(path string, tracker *progress.Tracker) (string, int64, error) {
	// Hashing is usually faster than VACUUM; keep overall bar at end-of-file
	// so the meter does not jump backwards.
	tracker.SetFileWritten(1<<62) // capped to fileExpect inside tracker
	return sqlitebak.HashFile(path)
}

func humanBytes(n int64) string {
	const unit = 1024
	if n < unit {
		return fmt.Sprintf("%d B", n)
	}
	div, exp := int64(unit), 0
	for v := n / unit; v >= unit; v /= unit {
		div *= unit
		exp++
	}
	return fmt.Sprintf("%.1f %cB", float64(n)/float64(div), "KMGTPE"[exp])
}
