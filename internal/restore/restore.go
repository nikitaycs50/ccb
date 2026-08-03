package restore

import (
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/nikitaycs50/ccb/internal/archive"
	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/detect"
	"github.com/nikitaycs50/ccb/internal/logx"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/progress"
	"github.com/nikitaycs50/ccb/internal/prompt"
	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/ui"
)

// Options configures restore.
type Options struct {
	ZipPath     string
	OutputDir   string // safety backup dir
	UserDir     string // Cursor User dir to restore into
	GlobalOnly  bool
	Workspace   string
	Yes         bool
	DryRun      bool
	NoAutoClose bool
	Verbose     bool
}

type target struct {
	zipMember string
	destPath  string
	isGlobal  bool
	label     string
	size      int64
}

// Run restores from zip into live Cursor storage.
func Run(opts Options) error {
	return run(opts, false)
}

func run(opts Options, skipSafety bool) error {
	zipPath, err := archive.ResolveZipPath(opts.ZipPath)
	if err != nil {
		return err
	}
	manifest, err := archive.ReadManifestFromZip(zipPath)
	if err != nil {
		return err
	}

	userDir := opts.UserDir
	if userDir == "" {
		userDir, err = paths.DefaultUserDir()
		if err != nil {
			return err
		}
	}
	safetyDir := opts.OutputDir
	if safetyDir == "" {
		safetyDir = "./ccb-backups"
	}
	if err := logx.Init(safetyDir, opts.Verbose); err != nil {
		return err
	}

	targets, err := buildTargets(manifest, zipPath, userDir, opts)
	if err != nil {
		return err
	}

	printRestorePlan(zipPath, userDir, manifest, targets)

	// --- Cursor running ---
	if detect.IsRunning() {
		fmt.Fprintln(os.Stderr, ui.Warning("Cursor is running — restore may fail or be overwritten immediately"))
		if !opts.NoAutoClose && !skipSafety {
			quit, err := detect.Quit(opts.Yes)
			if err != nil {
				fmt.Fprintln(os.Stderr, ui.Warning(err.Error()))
			}
			if !quit {
				ok, err := prompt.Confirm("Continue restore while Cursor is still running?", opts.Yes)
				if err != nil || !ok {
					return fmt.Errorf("restore cancelled — close Cursor and retry")
				}
				fmt.Fprintln(os.Stderr, ui.Warning("proceeding with Cursor running"))
			}
		}
	}

	if opts.DryRun {
		fmt.Println(ui.Hint("dry-run: no files written"))
		return nil
	}

	safetyPath := ""
	if !skipSafety {
		fmt.Fprintln(os.Stderr)
		fmt.Fprintln(os.Stderr, ui.Title("Phase 1/3 — Safety backup"))
		fmt.Fprintln(os.Stderr, ui.Hint("Restore overwrites live context data. A safety backup lets you undo a bad restore."))

		doBackup, err := prompt.ConfirmDefaultYes("Create a safety backup of your current Cursor data first?", opts.Yes)
		if err != nil {
			return err
		}
		if !doBackup {
			ok, err := prompt.ConfirmRequired("Restore WITHOUT a safety backup — this cannot be undone easily. Type y to continue")
			if err != nil || !ok {
				return fmt.Errorf("restore cancelled")
			}
		} else {
			safetyName := fmt.Sprintf("pre-restore-%s.zip", time.Now().Format("20060102-150405"))
			safetyPath = filepath.Join(safetyDir, safetyName)
			fmt.Fprintf(os.Stderr, "  %s %s\n", ui.Label("safety backup path:"), ui.Path(safetyPath))

			ok, err := prompt.ConfirmDefaultYes("Run safety backup now?", opts.Yes)
			if err != nil || !ok {
				return fmt.Errorf("restore cancelled")
			}

			if err := os.MkdirAll(safetyDir, 0o755); err != nil {
				return err
			}
			fmt.Fprintln(os.Stderr, ui.Cyan("Creating safety backup (same progress as ccb backup)…"))
			_, err = backup.Run(backup.Options{
				OutputDir:   safetyDir,
				UserDir:     userDir,
				GlobalOnly:  opts.GlobalOnly,
				Workspace:   opts.Workspace,
				Yes:         true,
				SkipMissing: true,
				ZipBasename: strings.TrimSuffix(filepath.Base(safetyPath), ".zip"),
			})
			if err != nil && !strings.Contains(err.Error(), "nothing to backup") {
				return fmt.Errorf("safety backup failed: %w", err)
			}
			fmt.Fprintf(os.Stderr, "%s %s\n", ui.Success("Safety backup ready:"), ui.Path(safetyPath))

			ok, err = prompt.ConfirmDefaultYes("Safety backup finished. Continue with restore?", opts.Yes)
			if err != nil || !ok {
				return fmt.Errorf("restore cancelled after safety backup (backup kept at %s)", safetyPath)
			}
		}
	}

	fmt.Fprintln(os.Stderr)
	fmt.Fprintln(os.Stderr, ui.Title("Phase 2/3 — Extract & verify from archive"))
	ok, err := prompt.ConfirmDefaultYes("Extract and integrity-check databases from the zip?", opts.Yes)
	if err != nil || !ok {
		return fmt.Errorf("restore cancelled")
	}

	tmpDir, err := os.MkdirTemp("", "ccb-restore-*")
	if err != nil {
		return err
	}
	defer os.RemoveAll(tmpDir)

	dbTargets := filterDBTargets(targets)
	extracted, err := extractAndVerify(zipPath, tmpDir, dbTargets, safetyPath, userDir)
	if err != nil {
		return err
	}

	fmt.Fprintln(os.Stderr)
	fmt.Fprintln(os.Stderr, ui.Title("Phase 3/3 — Write to live Cursor storage"))
	fmt.Fprintln(os.Stderr, ui.Warning("This will OVERWRITE the live files listed above."))
	ok, err = prompt.Confirm("Overwrite live Cursor data with verified archive contents?", opts.Yes)
	if err != nil || !ok {
		return fmt.Errorf("restore cancelled before writing live files")
	}

	if err := writeLive(extracted, dbTargets, safetyPath, userDir); err != nil {
		return err
	}

	// workspace.json (best-effort, no second prompt)
	for _, t := range targets {
		if !strings.HasSuffix(t.zipMember, "workspace.json") {
			continue
		}
		local := filepath.Join(tmpDir, filepath.Base(t.destPath))
		if err := archive.ExtractMember(zipPath, t.zipMember, local); err != nil {
			continue
		}
		_ = os.MkdirAll(filepath.Dir(t.destPath), 0o755)
		_ = atomicReplace(local, t.destPath, nil)
	}

	fmt.Println(ui.Success("Restore complete"))
	if safetyPath != "" {
		fmt.Printf("  %s %s\n", ui.Label("undo with:"), ui.Hint("ccb restore "+safetyPath))
	}
	return nil
}

func buildTargets(manifest *archive.Manifest, zipPath, userDir string, opts Options) ([]target, error) {
	var targets []target
	includeGlobal := manifest.Global != nil && opts.Workspace == ""
	if opts.GlobalOnly {
		includeGlobal = manifest.Global != nil
	}
	if opts.Workspace != "" {
		includeGlobal = false
	}

	if includeGlobal {
		targets = append(targets, target{
			zipMember: archive.GlobalDBZipPath,
			destPath:  filepath.Join(userDir, "globalStorage", "state.vscdb"),
			isGlobal:  true,
			label:     "global state.vscdb",
			size:      archive.MemberUncompressedSize(zipPath, archive.GlobalDBZipPath),
		})
	}

	for _, ws := range manifest.Workspaces {
		if opts.GlobalOnly {
			continue
		}
		if opts.Workspace != "" && !matchWS(ws.Hash, ws.ProjectPath, opts.Workspace) {
			continue
		}
		label := "workspace " + ws.Hash
		if len(ws.Hash) > 12 {
			label = "workspace " + ws.Hash[:12] + "…"
		}
		if ws.ProjectPath != "" {
			label = fmt.Sprintf("%s (%s)", label, filepath.Base(ws.ProjectPath))
		}
		member := archive.WorkspaceDBZipPath(ws.Hash)
		targets = append(targets, target{
			zipMember: member,
			destPath:  filepath.Join(userDir, "workspaceStorage", ws.Hash, "state.vscdb"),
			isGlobal:  false,
			label:     label,
			size:      archive.MemberUncompressedSize(zipPath, member),
		})
		targets = append(targets, target{
			zipMember: archive.WorkspaceJSONZipPath(ws.Hash),
			destPath:  filepath.Join(userDir, "workspaceStorage", ws.Hash, "workspace.json"),
			isGlobal:  false,
			label:     "workspace.json",
			size:      0,
		})
	}
	if len(targets) == 0 {
		return nil, fmt.Errorf("no matching members to restore")
	}
	return targets, nil
}

func printRestorePlan(zipPath, userDir string, manifest *archive.Manifest, targets []target) {
	fmt.Fprintln(os.Stderr, ui.Title("Restore — destructive overwrite"))
	fmt.Fprintf(os.Stderr, "  %s %s\n", ui.Label("archive:"), ui.Path(zipPath))
	fmt.Fprintf(os.Stderr, "  %s %s  %s %s  %s %d\n",
		ui.Label("created:"), manifest.CreatedAt,
		ui.Label("host:"), manifest.Hostname,
		ui.Label("workspaces in archive:"), len(manifest.Workspaces))
	fmt.Fprintf(os.Stderr, "  %s %s\n", ui.Label("target User dir:"), ui.Path(userDir))

	dbCount := 0
	for _, t := range targets {
		if strings.HasSuffix(t.zipMember, "state.vscdb") {
			dbCount++
		}
	}
	fmt.Fprintf(os.Stderr, "  %s %d database file(s) will be overwritten\n", ui.Label("scope:"), dbCount)

	shown := 0
	for _, t := range targets {
		if !strings.HasSuffix(t.zipMember, "state.vscdb") {
			continue
		}
		if shown < 8 {
			fmt.Fprintf(os.Stderr, "  %s %s\n", ui.Label("overwrite:"), ui.Path(t.destPath))
			shown++
		}
	}
	if dbCount > shown {
		fmt.Fprintf(os.Stderr, "  %s\n", ui.Hint(fmt.Sprintf("… and %d more", dbCount-shown)))
	}
}

func filterDBTargets(targets []target) []target {
	var out []target
	for _, t := range targets {
		if strings.HasSuffix(t.zipMember, "state.vscdb") {
			out = append(out, t)
		}
	}
	return out
}

func extractAndVerify(zipPath, tmpDir string, dbTargets []target, safetyPath, userDir string) (map[string]string, error) {
	var total int64
	for _, t := range dbTargets {
		sz := t.size
		if sz < 1 {
			sz = 1
		}
		total += sz
	}
	tracker := progress.NewTracker(total, len(dbTargets))
	extracted := map[string]string{}

	for i, t := range dbTargets {
		expect := t.size
		if expect < 1 {
			expect = 1
		}
		tracker.BeginFile(i+1, "extract "+t.label, expect)
		local := filepath.Join(tmpDir, fmt.Sprintf("%d-%s", i, filepath.Base(t.destPath)))
		err := archive.ExtractMemberWithProgress(zipPath, t.zipMember, local, func(n int64) {
			tracker.SetFileWritten(n)
		})
		if err != nil {
			return nil, rollback(safetyPath, userDir, fmt.Errorf("extract %s: %w", t.zipMember, err))
		}
		tracker.FinishFile()

		fmt.Fprintf(os.Stderr, "  %s %s\n", ui.Label("integrity:"), t.label)
		if err := schema.IntegrityCheck(local); err != nil {
			return nil, rollback(safetyPath, userDir, err)
		}
		if err := schema.Validate(local, t.isGlobal); err != nil {
			return nil, rollback(safetyPath, userDir, err)
		}
		fmt.Fprintf(os.Stderr, "  %s\n", ui.OK(t.label))
		extracted[t.destPath] = local
	}
	return extracted, nil
}

func writeLive(extracted map[string]string, dbTargets []target, safetyPath, userDir string) error {
	var total int64
	ordered := make([]target, 0, len(dbTargets))
	for _, t := range dbTargets {
		if _, ok := extracted[t.destPath]; !ok {
			continue
		}
		sz := t.size
		if info, err := os.Stat(extracted[t.destPath]); err == nil {
			sz = info.Size()
		}
		if sz < 1 {
			sz = 1
		}
		t.size = sz
		total += sz
		ordered = append(ordered, t)
	}
	tracker := progress.NewTracker(total, len(ordered))

	for i, t := range ordered {
		local := extracted[t.destPath]
		tracker.BeginFile(i+1, "write "+t.label, t.size)
		if err := os.MkdirAll(filepath.Dir(t.destPath), 0o755); err != nil {
			return rollback(safetyPath, userDir, err)
		}
		if err := atomicReplace(local, t.destPath, func(n int64) {
			tracker.SetFileWritten(n)
		}); err != nil {
			return rollback(safetyPath, userDir, err)
		}
		tracker.FinishFile()
		if err := schema.IntegrityCheck(t.destPath); err != nil {
			return rollback(safetyPath, userDir, err)
		}
	}
	return nil
}

func (o Options) WorkspaceSet() bool { return o.Workspace != "" }

func matchWS(hash, projectPath, filter string) bool {
	if strings.EqualFold(hash, filter) {
		return true
	}
	if projectPath != "" {
		return strings.Contains(projectPath, filter) || strings.HasSuffix(projectPath, filter)
	}
	return false
}

func atomicReplace(src, dest string, onProgress func(int64)) error {
	in, err := os.Open(src)
	if err != nil {
		return err
	}
	defer in.Close()
	info, _ := in.Stat()
	expect := int64(1)
	if info != nil {
		expect = info.Size()
	}

	tmp := dest + ".ccb-tmp"
	out, err := os.Create(tmp)
	if err != nil {
		return err
	}

	buf := make([]byte, 1024*1024)
	var n int64
	for {
		nr, er := in.Read(buf)
		if nr > 0 {
			nw, ew := out.Write(buf[:nr])
			n += int64(nw)
			if onProgress != nil {
				onProgress(n)
			}
			if ew != nil {
				out.Close()
				_ = os.Remove(tmp)
				return ew
			}
		}
		if er == io.EOF {
			break
		}
		if er != nil {
			out.Close()
			_ = os.Remove(tmp)
			return er
		}
	}
	if onProgress != nil {
		onProgress(expect)
	}
	if err := out.Close(); err != nil {
		_ = os.Remove(tmp)
		return err
	}
	return os.Rename(tmp, dest)
}

func rollback(safetyZip, userDir string, cause error) error {
	if safetyZip == "" {
		return cause
	}
	fmt.Fprintf(os.Stderr, "%s %v — attempting rollback from safety backup\n", ui.ErrorMsg("restore failed"), cause)
	rerr := run(Options{
		ZipPath:     safetyZip,
		UserDir:     userDir,
		Yes:         true,
		NoAutoClose: true,
	}, true)
	if rerr != nil {
		return fmt.Errorf("%v; rollback also failed: %w", cause, rerr)
	}
	return cause
}
