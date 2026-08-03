package e2e_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/testdb"
)

func TestCLIVersion(t *testing.T) {
	out := runCCB(t, "version")
	if !strings.Contains(out, "ccb ") {
		t.Fatalf("expected version output, got: %s", out)
	}
	if !strings.Contains(out, "NikitaY") {
		t.Fatalf("expected branding, got: %s", out)
	}
}

func TestCLIHelp(t *testing.T) {
	out := runCCB(t, "--help")
	for _, cmd := range []string{"backup", "restore", "list", "verify", "clean", "browse", "about"} {
		if !strings.Contains(out, cmd) {
			t.Fatalf("help missing command %q", cmd)
		}
	}
	ver := readVersion(t)
	if !strings.Contains(out, ver) {
		t.Fatalf("help missing version %q: %s", ver, out)
	}
}

func TestCLIAbout(t *testing.T) {
	out := runCCB(t, "about")
	ver := readVersion(t)
	for _, want := range []string{"Critical mental model", "What context includes", "context storage", "VACUUM INTO", "NikitaY", ver} {
		if !strings.Contains(out, want) {
			t.Fatalf("about missing %q: %s", want, out)
		}
	}
	outFlag := runCCB(t, "--about")
	if !strings.Contains(outFlag, "Critical mental model") || !strings.Contains(outFlag, ver) {
		t.Fatalf("--about flag failed")
	}
}

func TestCLIDefaultShowsVersion(t *testing.T) {
	out := runCCB(t)
	ver := readVersion(t)
	if !strings.Contains(out, ver) {
		t.Fatalf("default ccb run missing version %q: %s", ver, out)
	}
}

func TestCLIHelpAlignment(t *testing.T) {
	out := runCCB(t, "--no-color", "--help")

	cmdCols := descColumns(t, out, "Available Commands:", "Flags:")
	if len(cmdCols) < 3 {
		t.Fatalf("expected several command rows, got %v\n%s", cmdCols, out)
	}
	assertSameColumn(t, "commands", cmdCols, out)

	flagCols := descColumns(t, out, "Flags:", "Use \"")
	if len(flagCols) < 3 {
		t.Fatalf("expected several flag rows, got %v\n%s", flagCols, out)
	}
	assertSameColumn(t, "flags", flagCols, out)
}

func TestCLIMissingArgHints(t *testing.T) {
	for _, tc := range []struct {
		args []string
		want []string
	}{
		{
			args: []string{"list"},
			want: []string{"requires 1 argument", "Required argument: <zip-or-dir>", "ccb list ./ccb-backups/", "ccb list --help"},
		},
		{
			args: []string{"verify"},
			want: []string{"requires 1 argument", "Required argument: <zip>", "ccb verify ./ccb-backups/", "ccb verify --help"},
		},
	} {
		t.Run(strings.Join(tc.args, " "), func(t *testing.T) {
			out, err := runCCBAllowError(t, tc.args...)
			if err == nil {
				t.Fatal("expected failure")
			}
			for _, w := range tc.want {
				if !strings.Contains(out, w) {
					t.Fatalf("output missing %q:\n%s", w, out)
				}
			}
		})
	}
}

func TestCLIListHelpShowsExamples(t *testing.T) {
	out := runCCB(t, "list", "--help")
	if !strings.Contains(out, "Examples:") || !strings.Contains(out, "ccb list ./ccb-backups/") {
		t.Fatalf("list --help missing examples:\n%s", out)
	}
}

func descColumns(t *testing.T, out, startHeader, endPrefix string) []int {
	t.Helper()
	lines := strings.Split(out, "\n")
	var cols []int
	in := false
	for _, line := range lines {
		if strings.HasPrefix(line, startHeader) {
			in = true
			continue
		}
		if in {
			if line == "" || strings.HasPrefix(line, endPrefix) {
				break
			}
			// Description = last run of text after 2+ spaces from a padded name/flag
			idx := lastDescStart(line)
			if idx > 0 {
				cols = append(cols, idx)
			}
		}
	}
	return cols
}

func lastDescStart(line string) int {
	// Find the last gap of 2+ spaces before non-space (description column)
	best := -1
	for i := 0; i < len(line)-1; i++ {
		if line[i] == ' ' && line[i+1] == ' ' {
			j := i
			for j < len(line) && line[j] == ' ' {
				j++
			}
			if j < len(line) && j > 4 {
				best = j
			}
		}
	}
	return best
}

func assertSameColumn(t *testing.T, label string, cols []int, out string) {
	t.Helper()
	for i := 1; i < len(cols); i++ {
		if cols[i] != cols[0] {
			t.Fatalf("%s descriptions misaligned: col %d vs %d\n%s", label, cols[0], cols[i], out)
		}
	}
}

func TestCLIBackupDryRun(t *testing.T) {
	userDir := t.TempDir()
	if err := testdb.WriteFakeUserLayout(userDir); err != nil {
		t.Fatal(err)
	}
	outDir := t.TempDir()
	out := runCCB(t, "backup", "--user-dir", userDir, "-o", outDir, "--dry-run", "-y")
	if !strings.Contains(out, "dry-run") {
		t.Fatalf("expected dry-run message, got: %s", out)
	}
	entries, _ := os.ReadDir(outDir)
	for _, e := range entries {
		if strings.HasSuffix(e.Name(), ".zip") {
			t.Fatalf("dry-run should not create zip, found %s", e.Name())
		}
	}
}

func TestCLIBackupListVerify(t *testing.T) {
	userDir := t.TempDir()
	if err := testdb.WriteFakeUserLayout(userDir); err != nil {
		t.Fatal(err)
	}
	outDir := t.TempDir()
	runCCB(t, "backup", "--user-dir", userDir, "-o", outDir, "-y")

	zips, _ := filepath.Glob(filepath.Join(outDir, "ccb-*.zip"))
	if len(zips) != 1 {
		t.Fatalf("expected one backup zip, got %v", zips)
	}

	listOut := runCCB(t, "list", zips[0])
	if !strings.Contains(listOut, "tool_version") {
		t.Fatalf("list missing manifest fields: %s", listOut)
	}

	verifyOut := runCCB(t, "verify", zips[0])
	if !strings.Contains(verifyOut, "verify complete") {
		t.Fatalf("verify failed: %s", verifyOut)
	}
}

func TestCLIBrowseNonTTY(t *testing.T) {
	userDir := t.TempDir()
	if err := testdb.WriteFakeUserLayout(userDir); err != nil {
		t.Fatal(err)
	}
	out := runCCB(t, "browse", "--user-dir", userDir)
	if !strings.Contains(out, "PROJECT") || !strings.Contains(out, "interactive browse") {
		t.Fatalf("browse non-TTY output unexpected: %s", out)
	}
}

func TestCLICleanDryRun(t *testing.T) {
	userDir := t.TempDir()
	if err := testdb.WriteFakeUserLayout(userDir); err != nil {
		t.Fatal(err)
	}
	out := runCCB(t, "clean", "--user-dir", userDir, "--older-than", "180d", "--dry-run", "-y")
	if !strings.Contains(out, "dry-run") && !strings.Contains(out, "No workspace") {
		t.Fatalf("unexpected clean output: %s", out)
	}
}

func runCCB(t *testing.T, args ...string) string {
	t.Helper()
	out, err := runCCBAllowError(t, args...)
	if err != nil {
		t.Fatalf("ccb %v failed: %v\n%s", args, err, out)
	}
	return out
}

func runCCBAllowError(t *testing.T, args ...string) (string, error) {
	t.Helper()
	repoRoot, _ := filepath.Abs("../..")
	bin := filepath.Join(repoRoot, "bin", "ccb")
	if _, err := os.Stat(bin); os.IsNotExist(err) {
		t.Skip("bin/ccb not built — run make build first")
	}
	cmd := exec.Command(bin, args...)
	cmd.Dir = repoRoot
	combined, err := cmd.CombinedOutput()
	return string(combined), err
}

func readVersion(t *testing.T) string {
	t.Helper()
	repoRoot, _ := filepath.Abs("../..")
	data, err := os.ReadFile(filepath.Join(repoRoot, "VERSION"))
	if err != nil {
		t.Fatal(err)
	}
	return strings.TrimSpace(string(data))
}
