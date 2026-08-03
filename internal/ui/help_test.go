package ui_test

import (
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/ui"
	"github.com/spf13/cobra"
)

func TestHelpCommandColumnAlignment(t *testing.T) {
	ui.Disable()
	root := &cobra.Command{
		Use:   "ccb",
		Short: "test",
		Long:  "test long",
	}
	noop := func(cmd *cobra.Command, args []string) {}
	root.AddCommand(
		&cobra.Command{Use: "about", Short: "Explain what ccb is", Run: noop},
		&cobra.Command{Use: "completion", Short: "Generate completion", Run: noop},
		&cobra.Command{Use: "list", Short: "List archives", Run: noop},
	)
	ui.SetupCobra(root)

	var buf strings.Builder
	root.SetOut(&buf)
	_ = root.Help()
	out := buf.String()

	lines := strings.Split(out, "\n")
	var cmdLines []string
	inCmds := false
	for _, line := range lines {
		if strings.HasPrefix(line, "Available Commands:") {
			inCmds = true
			continue
		}
		if inCmds {
			if line == "" || strings.HasPrefix(line, "Flags:") {
				break
			}
			cmdLines = append(cmdLines, line)
		}
	}
	if len(cmdLines) < 2 {
		t.Fatalf("expected command rows, got: %q", out)
	}
	// Descriptions should start at the same column (after "  " + 12-char name + " ")
	col := -1
	for _, line := range cmdLines {
		// find first letter of description: after padded name
		trimmed := strings.TrimLeft(line, " ")
		parts := strings.Fields(trimmed)
		if len(parts) < 2 {
			continue
		}
		// Index of description = indent(2) + 12 + 1 space = 15
		idx := strings.Index(line, parts[1])
		if col < 0 {
			col = idx
		} else if idx != col {
			t.Fatalf("misaligned commands:\n%s\nvs\n%s\n(desc cols %d vs %d)", cmdLines[0], line, col, idx)
		}
	}
}

func TestHelpFlagColumnAlignment(t *testing.T) {
	ui.Refresh()
	// Force colors on for this test of padding-before-color logic via Disable path:
	ui.Disable()
	root := &cobra.Command{Use: "ccb", Short: "test", Long: "test"}
	root.Flags().Bool("about", false, "explain what ccb is and how it works")
	root.Flags().BoolP("verbose", "v", false, "verbose output")
	root.Flags().StringP("output", "o", "./ccb-backups", "output directory for backups")
	ui.SetupCobra(root)

	var buf strings.Builder
	root.SetOut(&buf)
	_ = root.Help()
	out := buf.String()

	lines := strings.Split(out, "\n")
	var flagLines []string
	inFlags := false
	for _, line := range lines {
		if strings.HasPrefix(line, "Flags:") {
			inFlags = true
			continue
		}
		if inFlags {
			if line == "" || strings.HasPrefix(line, "Use ") {
				break
			}
			flagLines = append(flagLines, line)
		}
	}
	if len(flagLines) < 2 {
		t.Fatalf("expected flag rows, got:\n%s", out)
	}
	col := -1
	for _, line := range flagLines {
		// Description starts after flag column + "  "
		idx := -1
		for i := 0; i < len(line)-1; i++ {
			if line[i] == ' ' && line[i+1] == ' ' {
				// find first non-space after this gap that looks like start of desc
				j := i
				for j < len(line) && line[j] == ' ' {
					j++
				}
				// Prefer the gap that leaves a non-empty description
				if j < len(line) && j > 4 {
					idx = j
				}
			}
		}
		if idx < 0 {
			continue
		}
		if col < 0 {
			col = idx
		} else if idx != col {
			t.Fatalf("misaligned flags:\n%q\n%q\n(desc start %d vs %d)\nfull:\n%s", flagLines[0], line, col, idx, out)
		}
	}
}
