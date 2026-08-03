package listcmd_test

import (
	"bytes"
	"os"
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/listcmd"
	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestListZip(t *testing.T) {
	userRoot := t.TempDir()
	outDir := t.TempDir()
	testdb.CreateFakeUserLayout(t, userRoot)

	res, err := backup.Run(backup.Options{
		OutputDir: outDir,
		UserDir:   userRoot,
		Yes:       true,
	})
	if err != nil {
		t.Fatal(err)
	}

	old := os.Stdout
	r, w, _ := os.Pipe()
	os.Stdout = w
	err = listcmd.Run(res.ZipPath)
	w.Close()
	os.Stdout = old

	var buf bytes.Buffer
	buf.ReadFrom(r)
	out := buf.String()

	if !strings.Contains(out, "Archive:") {
		t.Fatalf("missing header: %s", out)
	}
	if !strings.Contains(out, "Global:") {
		t.Fatalf("missing global section: %s", out)
	}
	if !strings.Contains(out, "Workspaces:") {
		t.Fatalf("missing workspaces: %s", out)
	}
}
