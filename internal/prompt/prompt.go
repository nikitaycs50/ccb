package prompt

import (
	"bufio"
	"fmt"
	"os"
	"strings"

	"github.com/nikitaycs50/ccb/internal/ui"
)

// Confirm asks Y/n unless yes is true (default no).
func Confirm(message string, yes bool) (bool, error) {
	if yes {
		fmt.Println(ui.Hint(message + " [auto-yes]"))
		return true, nil
	}
	fmt.Print(ui.Yellow(message + " [y/N]: "))
	reader := bufio.NewReader(os.Stdin)
	line, err := reader.ReadString('\n')
	if err != nil {
		return false, err
	}
	line = strings.ToLower(strings.TrimSpace(line))
	return line == "y" || line == "yes", nil
}

// ConfirmDefaultYes asks Y/n with empty Enter = yes (safer for recommended actions).
func ConfirmDefaultYes(message string, autoYes bool) (bool, error) {
	if autoYes {
		fmt.Println(ui.Hint(message + " [auto-yes]"))
		return true, nil
	}
	fmt.Print(ui.Yellow(message + " [Y/n]: "))
	reader := bufio.NewReader(os.Stdin)
	line, err := reader.ReadString('\n')
	if err != nil {
		return false, err
	}
	line = strings.ToLower(strings.TrimSpace(line))
	if line == "" || line == "y" || line == "yes" {
		return true, nil
	}
	return false, nil
}

// ConfirmRequired always prompts even if yes is true (for destructive no-backup clean).
func ConfirmRequired(message string) (bool, error) {
	fmt.Print(ui.Yellow(message + " [y/N]: "))
	reader := bufio.NewReader(os.Stdin)
	line, err := reader.ReadString('\n')
	if err != nil {
		return false, err
	}
	line = strings.ToLower(strings.TrimSpace(line))
	return line == "y" || line == "yes", nil
}

// OverwriteChoice handles existing zip file: overwrite, suffix, or abort.
func OverwriteChoice(path string, autoYes bool) (string, error) {
	if autoYes {
		return suffixPath(path), nil
	}
	fmt.Printf("%s %s\n", ui.Yellow("File exists:"), ui.Path(path))
	fmt.Print(ui.Yellow("Overwrite? [y/N/s suffix]: "))
	reader := bufio.NewReader(os.Stdin)
	line, err := reader.ReadString('\n')
	if err != nil {
		return "", err
	}
	line = strings.ToLower(strings.TrimSpace(line))
	switch line {
	case "y", "yes":
		return path, nil
	case "s", "suffix":
		return suffixPath(path), nil
	default:
		return "", fmt.Errorf("aborted: file exists")
	}
}

func suffixPath(path string) string {
	for i := 1; i < 1000; i++ {
		candidate := strings.TrimSuffix(path, ".zip") + fmt.Sprintf("-%d.zip", i)
		if _, err := os.Stat(candidate); os.IsNotExist(err) {
			return candidate
		}
	}
	return path
}
