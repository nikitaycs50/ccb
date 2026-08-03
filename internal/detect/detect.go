package detect

import (
	"fmt"
	"os"
	"os/exec"
	"runtime"
	"strings"
)

const processName = "Cursor"

// IsRunning reports whether Cursor appears to be running.
func IsRunning() bool {
	switch runtime.GOOS {
	case "darwin", "linux":
		out, err := exec.Command("pgrep", "-x", processName).Output()
		return err == nil && len(strings.TrimSpace(string(out))) > 0
	default:
		return false
	}
}

// Quit offers to terminate Cursor. Returns true if quit was attempted/succeeded.
func Quit(autoYes bool) (bool, error) {
	if !IsRunning() {
		return false, nil
	}
	if !autoYes {
		fmt.Print("Cursor is running. Quit Cursor now? [y/N]: ")
		var answer string
		fmt.Scanln(&answer)
		answer = strings.ToLower(strings.TrimSpace(answer))
		if answer != "y" && answer != "yes" {
			return false, nil
		}
	}
	switch runtime.GOOS {
	case "darwin":
		script := `tell application "Cursor" to quit`
		if err := exec.Command("osascript", "-e", script).Run(); err != nil {
			return false, fmt.Errorf("failed to quit Cursor via osascript: %w", err)
		}
	case "linux":
		if err := exec.Command("pkill", "-x", processName).Run(); err != nil {
			return false, fmt.Errorf("failed to quit Cursor via pkill: %w", err)
		}
	}
	// Brief wait for process to exit
	for i := 0; i < 20; i++ {
		if !IsRunning() {
			return true, nil
		}
		// simple sleep without importing time in hot path — use syscall via exec sleep
		_ = exec.Command("sleep", "0.25").Run()
	}
	return true, fmt.Errorf("Cursor still running after quit attempt")
}

// CursorVersion attempts best-effort version detection.
func CursorVersion() *string {
	switch runtime.GOOS {
	case "darwin":
		plist := "/Applications/Cursor.app/Contents/Info.plist"
		if _, err := os.Stat(plist); err == nil {
			out, err := exec.Command("defaults", "read", plist, "CFBundleShortVersionString").Output()
			if err == nil {
				v := strings.TrimSpace(string(out))
				return &v
			}
		}
	case "linux":
		out, err := exec.Command("cursor", "--version").Output()
		if err == nil {
			v := strings.TrimSpace(string(out))
			return &v
		}
	}
	return nil
}
