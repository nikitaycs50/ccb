package about

import (
	"fmt"
	"os"

	"github.com/nikitaycs50/ccb/internal/ui"
	"github.com/nikitaycs50/ccb/internal/version"
)

// Run prints the tool story: problem, mental model, commands, safety, and docs pointers.
func Run() error {
	out := os.Stdout
	fmt.Fprintln(out, ui.Title("Cursor Context Backup (ccb)")+" "+ui.Value(version.Version))
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Bold("What it is"))
	fmt.Fprintln(out, "Scriptable backup, restore, and cleanup for Cursor context storage on macOS and Linux.")
	fmt.Fprintln(out, "Context is more than chat: conversations, agent state, checkpoints, and in-database artifacts.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Bold("The problem"))
	fmt.Fprintln(out, "Cursor stores composer/agent context in local SQLite files (state.vscdb) with no")
	fmt.Fprintln(out, "official export, sync, or backup. Context can be lost on reinstall, OS migration,")
	fmt.Fprintln(out, "disk cleanup, or Cursor reset.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Bold("What ccb does"))
	fmt.Fprintln(out, "Creates consistent SQLite snapshots (safe under WAL, even while Cursor is running),")
	fmt.Fprintln(out, "packages them as verified zip archives, and supports restore with automatic")
	fmt.Fprintln(out, "rollback. It moves bytes — it does not parse or search context.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("Critical mental model"))
	fmt.Fprintln(out, ui.Label("Global")+"  globalStorage/state.vscdb")
	fmt.Fprintln(out, "  Almost all context (composerData, bubbleId, checkpointId, agentKv, …) — often multi-GB.")
	fmt.Fprintln(out, ui.Label("Workspace")+"  workspaceStorage/<hash>/state.vscdb")
	fmt.Fprintln(out, "  Thread index (composer.composerData) — context won't appear in UI without it.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Bold("Both stores are needed for a usable restore.")+" A default backup includes global + all workspaces.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("What context includes"))
	bullet("Composer threads and message bubbles")
	bullet("Agent state, checkpoints, and request context (agentKv, checkpointId, …)")
	bullet("Artifacts stored inside state.vscdb (whole-file backup — no parsing)")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("What is not included"))
	bullet("Project source code, git, editor settings, or .cursor/rules")
	bullet("Separate on-disk attachment files outside the SQLite databases")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("Commands"))
	printCommand("backup", "Snapshot global + workspace DBs into a zip")
	printCommand("restore <zip>", "Overwrite live storage from archive (offers pre-restore safety zip)")
	printCommand("list <zip-or-dir>", "Print manifest without extracting")
	printCommand("verify <zip>", "Zip CRC + SQLite integrity + schema checks")
	printCommand("clean", "Remove stale workspace folders (never touches global)")
	printCommand("browse", "Browse workspace storage interactively (MC-style TUI)")
	printCommand("version", "Print version and copyright")
	printCommand("about", "Show this overview")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Hint("Common flags: -o/--output  -y/--yes  --dry-run  -v/--verbose  --no-color"))
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("Safety highlights"))
	bullet("SQLite online backup (VACUUM INTO) — not raw file copy — safe under WAL")
	bullet("Schema fail-loud on global; incomplete workspaces skipped with a warning")
	bullet("Pre-restore safety zip — offered on restore (default Yes); skip only after extra confirm")
	bullet("Rollback on integrity failure during restore")
	bullet("clean / browse never touch global storage; --backup-first is on by default")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("--workspace semantics"))
	fmt.Fprintln(out, "ccb backup --workspace <path|hash> archives that workspace folder only (no global).")
	fmt.Fprintln(out, "Use for pruning backups. For full context migration, run a default full backup.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("Non-goals (v1)"))
	fmt.Fprintln(out, "No cloud sync, context parsing/search, Windows support, merge-restore, or incremental backups.")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Title("Documentation"))
	fmt.Fprintln(out, "  docs/SCOPE.md          what context means; included / not included")
	fmt.Fprintln(out, "  docs/HOW-TO.md         installation and usage")
	fmt.Fprintln(out, "  docs/ARCHIVE-FORMAT.md zip layout and manifest")
	fmt.Fprintln(out, "  docs/SAFETY.md         WAL, rollback, threat model")
	fmt.Fprintln(out, "  docs/VERSIONING.md     release version bumps")
	fmt.Fprintln(out, "  docs/ROADMAP.md        planned features")
	fmt.Fprintln(out)
	fmt.Fprintln(out, ui.Hint(version.Banner()+" — MIT License, no telemetry."))
	return nil
}

func printCommand(name, desc string) {
	fmt.Fprintf(os.Stdout, "  %s  %s\n", ui.CommandName(name), desc)
}

func bullet(s string) {
	fmt.Fprintf(os.Stdout, "  %s %s\n", ui.Green("•"), s)
}
