package main

import (
	"strings"
	"testing"

	"github.com/spf13/cobra"
)

func TestExactArgsHintShowsExamples(t *testing.T) {
	cmd := &cobra.Command{Use: "list"}
	cmd.Args = exactArgsHint(1, "<zip-or-dir>", "ccb list ./ccb-backups/")

	err := cmd.Args(cmd, nil)
	if err == nil {
		t.Fatal("expected error for missing args")
	}
	msg := err.Error()
	for _, want := range []string{
		"requires 1 argument(s), received 0",
		"Required argument: <zip-or-dir>",
		"ccb list ./ccb-backups/",
		"ccb list --help",
	} {
		if !strings.Contains(msg, want) {
			t.Fatalf("error missing %q:\n%s", want, msg)
		}
	}
}

func TestExactArgsHintAcceptsOne(t *testing.T) {
	cmd := &cobra.Command{Use: "verify"}
	cmd.Args = exactArgsHint(1, "<zip>", "ccb verify ./x.zip")
	if err := cmd.Args(cmd, []string{"./x.zip"}); err != nil {
		t.Fatal(err)
	}
}
