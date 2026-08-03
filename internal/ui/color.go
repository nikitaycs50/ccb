package ui

import (
	"os"

	"github.com/mattn/go-isatty"
)

const (
	reset   = "\033[0m"
	bold    = "\033[1m"
	dim     = "\033[2m"
	red     = "\033[31m"
	green   = "\033[32m"
	yellow  = "\033[33m"
	blue    = "\033[34m"
	magenta = "\033[35m"
	cyan    = "\033[36m"
)

var enabled = true

func init() {
	Refresh()
}

// Refresh re-detects color support (TTY + NO_COLOR). Call after parsing --no-color.
func Refresh() {
	if os.Getenv("NO_COLOR") != "" {
		enabled = false
		return
	}
	enabled = isatty.IsTerminal(os.Stdout.Fd()) || isatty.IsTerminal(os.Stderr.Fd())
}

// Disable turns off color output.
func Disable() { enabled = false }

// Enabled reports whether ANSI colors are active.
func Enabled() bool { return enabled }

func wrap(code, s string) string {
	if !enabled || s == "" {
		return s
	}
	return code + s + reset
}

func Bold(s string) string       { return wrap(bold, s) }
func Dim(s string) string        { return wrap(dim, s) }
func Red(s string) string        { return wrap(red, s) }
func Green(s string) string      { return wrap(green, s) }
func Yellow(s string) string     { return wrap(yellow, s) }
func Blue(s string) string       { return wrap(blue, s) }
func Magenta(s string) string    { return wrap(magenta, s) }
func Cyan(s string) string       { return wrap(cyan, s) }
func Title(s string) string      { return Bold(Cyan(s)) }
func Label(s string) string      { return Bold(s) }
func Value(s string) string      { return Cyan(s) }
func Path(s string) string       { return Blue(s) }
func CommandName(s string) string { return Green(s) }
func Success(s string) string    { return Green(s) }
func Warning(s string) string    { return Yellow("warning: " + s) }
func ErrorMsg(s string) string   { return Red("error: " + s) }
func Hint(s string) string       { return Dim(s) }
func OK(s string) string         { return Green(s + ": ok") }
