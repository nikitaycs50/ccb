package version_test

import (
	"os"
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/version"
)

func TestBanner(t *testing.T) {
	b := version.Banner()
	if !strings.Contains(b, "NikitaY") || !strings.Contains(b, "nikitay.com") {
		t.Fatalf("unexpected banner: %s", b)
	}
}

func TestVersionMatchesFile(t *testing.T) {
	data, err := os.ReadFile("../../VERSION")
	if err != nil {
		t.Skip("VERSION file not found from test cwd")
	}
	want := strings.TrimSpace(string(data))
	if version.Version != want {
		t.Fatalf("version.Version=%q VERSION file=%q — run scripts/bump-version.sh to sync", version.Version, want)
	}
}
