package browse

import (
	"fmt"
	"os"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/mattn/go-isatty"
	"github.com/nikitaycs50/ccb/internal/paths"
	"github.com/nikitaycs50/ccb/internal/ui"
	"github.com/nikitaycs50/ccb/internal/workspaces"
)

// Options configures browse.
type Options struct {
	UserDir     string
	OutputDir   string
	MissingOnly bool
	BackupFirst bool
	Yes         bool
	DryRun      bool
}

// Run opens the workspace browser TUI or prints a table when not a TTY.
func Run(opts Options) error {
	initStyles()

	userDir := opts.UserDir
	if userDir == "" {
		var err error
		userDir, err = paths.DefaultUserDir()
		if err != nil {
			return err
		}
	}

	entries, err := workspaces.Scan(userDir)
	if err != nil {
		return err
	}
	if opts.MissingOnly {
		entries = filterMissing(entries)
	}

	if !isatty.IsTerminal(os.Stdout.Fd()) || !isatty.IsTerminal(os.Stdin.Fd()) {
		if len(entries) == 0 {
			fmt.Println(ui.Hint("No workspace storage folders found"))
			return nil
		}
		PrintNonTTYTable(entries)
		return nil
	}

	if len(entries) == 0 {
		fmt.Println(ui.Hint("No workspace storage folders found"))
		return nil
	}

	opts.UserDir = userDir
	m := newModel(entries, opts)
	p := tea.NewProgram(m, tea.WithAltScreen())
	final, err := p.Run()
	if err != nil {
		return err
	}
	if fm, ok := final.(model); ok && fm.err != nil {
		return fm.err
	}
	return nil
}

func filterMissing(entries []workspaces.Entry) []workspaces.Entry {
	var out []workspaces.Entry
	for _, e := range entries {
		if e.MissingProj {
			out = append(out, e)
		}
	}
	return out
}
