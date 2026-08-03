package verify

import (
	"fmt"
	"os"

	"github.com/nikitaycs50/ccb/internal/archive"
	"github.com/nikitaycs50/ccb/internal/schema"
	"github.com/nikitaycs50/ccb/internal/ui"
)

// Run validates zip integrity and all contained databases.
func Run(zipPath string) error {
	if err := archive.VerifyZipIntegrity(zipPath); err != nil {
		return fmt.Errorf("zip integrity: %w", err)
	}
	fmt.Println(ui.OK("zip CRC"))

	m, err := archive.ReadManifestFromZip(zipPath)
	if err != nil {
		return err
	}

	tmpDir, err := os.MkdirTemp("", "ccb-verify-*")
	if err != nil {
		return err
	}
	defer os.RemoveAll(tmpDir)

	if m.Global != nil {
		dest := tmpDir + "/global-state.vscdb"
		if err := archive.ExtractMember(zipPath, archive.GlobalDBZipPath, dest); err != nil {
			return err
		}
		if err := checkDB(dest, true); err != nil {
			return fmt.Errorf("global: %w", err)
		}
		fmt.Println(ui.OK("global/state.vscdb"))
	}

	for _, ws := range m.Workspaces {
		member := archive.WorkspaceDBZipPath(ws.Hash)
		dest := tmpDir + "/" + ws.Hash + ".vscdb"
		if err := archive.ExtractMember(zipPath, member, dest); err != nil {
			return fmt.Errorf("workspace %s: %w", ws.Hash, err)
		}
		if err := checkDB(dest, false); err != nil {
			return fmt.Errorf("workspace %s: %w", ws.Hash, err)
		}
		fmt.Printf("%s\n", ui.OK("workspaces/"+ws.Hash[:8]+"…/state.vscdb"))
	}

	zipSHA, err := archive.ZipSHA256(zipPath)
	if err != nil {
		return err
	}
	fmt.Printf("\n%s — %s %s\n", ui.Success("verify complete"), ui.Label("sha256:"), ui.Value(zipSHA))
	return nil
}

func checkDB(path string, isGlobal bool) error {
	if err := schema.IntegrityCheck(path); err != nil {
		return err
	}
	return schema.Validate(path, isGlobal)
}
