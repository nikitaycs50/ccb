package ui

import (
	"fmt"
	"regexp"
	"strings"
	"unicode/utf8"

	"github.com/nikitaycs50/ccb/internal/version"
	"github.com/spf13/cobra"
)

const (
	cmdNameWidth  = 12 // longest command name today: "completion" (10)
	flagColWidth  = 26 // room for "-o, --output string" style names
)

const rootHelpTemplate = `{{with (or .Long .Short)}}{{. | trim | titleColor}}

{{versionLine}}
{{end}}{{if .Runnable}}
{{bold "Usage:"}}
  {{usageColor .UseLine}}
{{end}}{{if .HasAvailableSubCommands}}

{{bold "Available Commands:"}}{{range .Commands}}{{if (or .IsAvailableCommand (eq .Name "help"))}}
{{cmdRow .Name .Short}}{{end}}{{end}}{{end}}{{if .HasAvailableLocalFlags}}

{{bold "Flags:"}}{{range .LocalFlags.FlagUsages | flagLines}}
{{.}}{{end}}{{end}}{{if .HasAvailableInheritedFlags}}

{{bold "Global Flags:"}}{{range .InheritedFlags.FlagUsages | flagLines}}
{{.}}{{end}}{{end}}{{if .HasHelpSubCommands}}

{{bold "Additional help topics:"}}{{range .Commands}}{{if .IsAdditionalHelpTopicCommand}}
{{cmdRow .Name .Short}}{{end}}{{end}}{{end}}{{if .HasAvailableSubCommands}}

{{hint (printf "Use \"%s [command] --help\" for more information about a command." .CommandPath)}}{{end}}
`

const subHelpTemplate = `{{with (or .Long .Short)}}{{. | trim}}
{{end}}{{if .Runnable}}
{{bold "Usage:"}}
  {{usageColor .UseLine}}
{{end}}{{if .HasAvailableSubCommands}}

{{bold "Available Commands:"}}{{range .Commands}}{{if (or .IsAvailableCommand (eq .Name "help"))}}
{{cmdRow .Name .Short}}{{end}}{{end}}{{end}}{{if .HasAvailableLocalFlags}}

{{bold "Flags:"}}{{range .LocalFlags.FlagUsages | flagLines}}
{{.}}{{end}}{{end}}{{if .HasAvailableInheritedFlags}}

{{bold "Global Flags:"}}{{range .InheritedFlags.FlagUsages | flagLines}}
{{.}}{{end}}{{end}}{{if .HasExample}}

{{bold "Examples:"}}{{range .Example | exampleLines}}
  {{usageColor .}}{{end}}{{end}}

{{hint (printf "ccb %s" appVersion)}}
`

var flagLineRe = regexp.MustCompile(`^(\s*)(\S.*?)\s{2,}(.*)$`)

func SetupCobra(root *cobra.Command) {
	root.Version = version.Version
	root.SetHelpTemplate(rootHelpTemplate)
	root.SetUsageTemplate(rootHelpTemplate)
	for _, c := range root.Commands() {
		c.SetHelpTemplate(subHelpTemplate)
		c.SetUsageTemplate(subHelpTemplate)
	}
}

func init() {
	cobra.AddTemplateFunc("bold", Bold)
	cobra.AddTemplateFunc("cmdColor", CommandName)
	cobra.AddTemplateFunc("usageColor", func(s string) string { return Cyan(s) })
	cobra.AddTemplateFunc("titleColor", Title)
	cobra.AddTemplateFunc("hint", Hint)
	cobra.AddTemplateFunc("trim", strings.TrimSpace)
	cobra.AddTemplateFunc("flagLines", colorFlagUsages)
	cobra.AddTemplateFunc("cmdRow", cmdRow)
	cobra.AddTemplateFunc("appVersion", func() string { return version.Version })
	cobra.AddTemplateFunc("versionLine", func() string {
		return CommandName("ccb") + " " + Value(version.Version)
	})
	cobra.AddTemplateFunc("exampleLines", exampleLines)
}

// exampleLines splits a cobra Example block into non-empty trimmed lines.
func exampleLines(raw string) []string {
	var out []string
	for _, line := range strings.Split(strings.TrimSpace(raw), "\n") {
		line = strings.TrimSpace(line)
		if line != "" {
			out = append(out, line)
		}
	}
	return out
}

// cmdRow formats "  <name padded>  <short>" with color only on the name.
// Pads before coloring so ANSI codes do not break column alignment.
func cmdRow(name, short string) string {
	padded := padRight(name, cmdNameWidth)
	return "  " + CommandName(padded) + " " + short
}

func colorFlagUsages(raw string) []string {
	rawLines := strings.Split(strings.TrimRight(raw, "\n"), "\n")
	type parsed struct {
		lead string
		name string
		desc string
	}
	var rows []parsed
	maxEnd := 0 // visible end column of lead+name
	for _, line := range rawLines {
		if strings.TrimSpace(line) == "" {
			continue
		}
		m := flagLineRe.FindStringSubmatch(line)
		if m == nil {
			rows = append(rows, parsed{lead: "  ", name: strings.TrimSpace(line), desc: ""})
			continue
		}
		lead, name, desc := m[1], m[2], m[3]
		if end := utf8.RuneCountInString(lead + name); end > maxEnd {
			maxEnd = end
		}
		rows = append(rows, parsed{lead: lead, name: name, desc: desc})
	}
	if maxEnd < flagColWidth {
		maxEnd = flagColWidth
	}
	out := make([]string, 0, len(rows))
	for _, r := range rows {
		pad := maxEnd - utf8.RuneCountInString(r.lead+r.name)
		if pad < 0 {
			pad = 0
		}
		gap := strings.Repeat(" ", pad)
		if r.desc == "" {
			out = append(out, r.lead+Yellow(r.name)+gap)
			continue
		}
		out = append(out, r.lead+Yellow(r.name)+gap+"  "+Dim(r.desc))
	}
	return out
}

func padRight(s string, width int) string {
	n := utf8.RuneCountInString(s)
	if n >= width {
		return s
	}
	return s + strings.Repeat(" ", width-n)
}

// PrintVersion prints colored version output.
func PrintVersion(name, ver, banner string) {
	fmt.Printf("%s %s\n", CommandName(name), Value(ver))
	fmt.Println(Hint(banner))
}
