package version

// Version is the release version. Canonical source: ../../VERSION (repo root).
// Updated by scripts/bump-version.sh; overridden at link time via -ldflags in Makefile.
var Version = "1.0.0"

const (
	Author    = "NikitaY"
	Copyright = "Copyright (c) 2026 NikitaY"
	Website   = "https://nikitay.com"
)

// Banner returns a one-line branding string for CLI output.
func Banner() string {
	return Copyright + " (" + Website + ")"
}
