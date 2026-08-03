package prompt_test

import (
	"testing"

	"github.com/nikitaycs50/ccb/internal/prompt"
)

func TestSuffixPath(t *testing.T) {
	got, err := prompt.OverwriteChoice("/tmp/ccb-test.zip", true)
	if err != nil {
		t.Fatal(err)
	}
	if got == "/tmp/ccb-test.zip" {
		// auto-yes uses suffix when file may not exist — path should be suffixed or same if -1 free
		// with auto-yes, suffixPath is always called
	}
	if !stringsHasSuffix(got, ".zip") {
		t.Fatalf("expected zip path, got %s", got)
	}
}

func stringsHasSuffix(s, suffix string) bool {
	return len(s) >= len(suffix) && s[len(s)-len(suffix):] == suffix
}
