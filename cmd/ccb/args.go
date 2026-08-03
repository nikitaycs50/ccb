package main

import (
	"fmt"
	"strings"

	"github.com/spf13/cobra"
)

// exactArgsHint validates positional arg count and prints examples when wrong.
func exactArgsHint(n int, argDesc string, examples ...string) cobra.PositionalArgs {
	return func(cmd *cobra.Command, args []string) error {
		if len(args) == n {
			return nil
		}
		var b strings.Builder
		fmt.Fprintf(&b, "requires %d argument(s), received %d", n, len(args))
		fmt.Fprintf(&b, "\n\nRequired argument: %s", argDesc)
		if len(examples) > 0 {
			b.WriteString("\n\nExamples:")
			for _, ex := range examples {
				fmt.Fprintf(&b, "\n  %s", ex)
			}
		}
		b.WriteString("\n\nRun \"ccb ")
		b.WriteString(cmd.Name())
		b.WriteString(" --help\" for more information.")
		return fmt.Errorf(b.String())
	}
}
