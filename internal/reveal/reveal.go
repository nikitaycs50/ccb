package reveal

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"

	"github.com/mattn/go-isatty"
	"github.com/nikitaycs50/ccb/internal/prompt"
)

// Supported reports whether the OS can reveal files in a graphical file manager.
func Supported() bool {
	return runtime.GOOS == "darwin"
}

// Reveal selects path in Finder (macOS: open -R).
func Reveal(path string) error {
	if !Supported() {
		return nil
	}
	abs, err := filepath.Abs(path)
	if err != nil {
		return fmt.Errorf("resolve path for reveal: %w", err)
	}
	if _, err := os.Stat(abs); err != nil {
		return fmt.Errorf("reveal %s: %w", abs, err)
	}
	if err := exec.Command("open", "-R", abs).Run(); err != nil {
		return fmt.Errorf("reveal in Finder: %w", err)
	}
	return nil
}

// OfferAfterBackup prompts on macOS (TTY only) to reveal the new backup zip in Finder.
// Skipped when dryRun, on non-macOS, without a TTY, or when yes is true (automation).
// forceReveal reveals immediately without prompting.
func OfferAfterBackup(path string, yes, forceReveal, dryRun bool) error {
	if dryRun || !Supported() {
		return nil
	}
	if forceReveal {
		return Reveal(path)
	}
	if yes {
		return nil
	}
	if !isatty.IsTerminal(os.Stdin.Fd()) {
		return nil
	}
	ok, err := prompt.ConfirmDefaultYes("Reveal backup in Finder?", false)
	if err != nil {
		return err
	}
	if !ok {
		return nil
	}
	return Reveal(path)
}
