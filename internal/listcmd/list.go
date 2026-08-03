package listcmd

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"text/tabwriter"

	"github.com/nikitaycs50/ccb/internal/archive"
	"github.com/nikitaycs50/ccb/internal/ui"
)

// Run lists manifest contents of zip or directory of zips.
func Run(path string) error {
	info, err := os.Stat(path)
	if err != nil {
		return err
	}
	if info.IsDir() {
		return listDir(path)
	}
	return listZip(path)
}

func listDir(dir string) error {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return err
	}
	w := tabwriter.NewWriter(os.Stdout, 0, 0, 2, ' ', 0)
	fmt.Fprintln(w, ui.Bold("FILE\tCREATED\tHOST\tWORKSPACES\tGLOBAL"))
	for _, e := range entries {
		if e.IsDir() || !strings.HasPrefix(e.Name(), "ccb-") || !strings.HasSuffix(e.Name(), ".zip") {
			continue
		}
		full := filepath.Join(dir, e.Name())
		m, err := archive.ReadManifestFromZip(full)
		if err != nil {
			fmt.Fprintf(w, "%s\t(error)\t\t\t\n", e.Name())
			continue
		}
		global := "no"
		if m.Global != nil {
			global = fmt.Sprintf("yes (%d B)", m.Global.SizeBytes)
		}
		fmt.Fprintf(w, "%s\t%s\t%s\t%d\t%s\n", e.Name(), m.CreatedAt, m.Hostname, len(m.Workspaces), global)
	}
	w.Flush()
	return nil
}

func listZip(zipPath string) error {
	m, err := archive.ReadManifestFromZip(zipPath)
	if err != nil {
		return err
	}
	fmt.Printf("%s %s\n", ui.Title("Archive:"), ui.Path(zipPath))
	fmt.Printf("  %s %s\n", ui.Label("tool_version:"), ui.Value(m.ToolVersion))
	fmt.Printf("  %s %s\n", ui.Label("created_at:"), m.CreatedAt)
	fmt.Printf("  %s %s\n", ui.Label("hostname:"), m.Hostname)
	fmt.Printf("  %s %s\n", ui.Label("os:"), m.OS)
	if m.CursorVersion != nil {
		fmt.Printf("  %s %s\n", ui.Label("cursor:"), ui.Value(*m.CursorVersion))
	}
	if m.Global != nil {
		fmt.Printf("\n%s\n  %s %d bytes\n  %s %s\n",
			ui.Title("Global:"), ui.Label("size:"), m.Global.SizeBytes,
			ui.Label("sha256:"), ui.Value(m.Global.SHA256))
	}
	if len(m.Workspaces) > 0 {
		fmt.Printf("\n%s\n", ui.Title("Workspaces:"))
		w := tabwriter.NewWriter(os.Stdout, 0, 0, 2, ' ', 0)
		fmt.Fprintln(w, ui.Bold("HASH\tPROJECT\tSIZE\tSHA256"))
		for _, ws := range m.Workspaces {
			proj := ws.ProjectPath
			if proj == "" {
				proj = "(unknown)"
			}
			hash := ws.Hash
			if len(hash) > 12 {
				hash = hash[:12] + "…"
			}
			fmt.Fprintf(w, "%s\t%s\t%d\t%s…\n", hash, proj, ws.SizeBytes, ws.SHA256[:16])
		}
		w.Flush()
	}
	return nil
}
