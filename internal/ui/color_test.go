package ui_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/ui"
)

func TestWrapDisabled(t *testing.T) {
	ui.Disable()
	if ui.Green("x") != "x" {
		t.Fatal("expected no color when disabled")
	}
	if ui.Enabled() {
		t.Fatal("expected disabled")
	}
}

func TestWrapEnabled(t *testing.T) {
	// Force enable for unit test (non-TTY in CI)
	ui.Refresh()
	// When not TTY, colors may be off — just verify no panic
	_ = ui.Title("test")
	_ = ui.CommandName("backup")
	_ = ui.Warning("msg")
}
