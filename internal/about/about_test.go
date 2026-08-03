package about_test

import (
	"bytes"
	"os"
	"strings"
	"testing"

	"github.com/nikitaycs50/ccb/internal/about"
	"github.com/nikitaycs50/ccb/internal/version"
)

func TestRunContainsStorySections(t *testing.T) {
	old := os.Stdout
	r, w, _ := os.Pipe()
	os.Stdout = w

	err := about.Run()
	w.Close()
	os.Stdout = old

	var buf bytes.Buffer
	buf.ReadFrom(r)
	out := buf.String()

	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{
		"Critical mental model",
		"globalStorage/state.vscdb",
		"What context includes",
		"What is not included",
		"context storage",
		"Safety highlights",
		"VACUUM INTO",
		"browse",
		"Non-goals",
		"NikitaY",
		version.Version,
	} {
		if !strings.Contains(out, want) {
			t.Fatalf("about output missing %q", want)
		}
	}
}
