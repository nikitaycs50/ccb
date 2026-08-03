package browse

import "github.com/charmbracelet/x/ansi"

// cellWidth returns visible terminal columns, ignoring ANSI escape codes.
func cellWidth(s string) int {
	return ansi.StringWidth(s)
}
