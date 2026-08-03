package main

import (
	"fmt"
	"os"
	"strings"

	"github.com/nikitaycs50/ccb/internal/about"
	"github.com/nikitaycs50/ccb/internal/backup"
	"github.com/nikitaycs50/ccb/internal/browse"
	"github.com/nikitaycs50/ccb/internal/clean"
	"github.com/nikitaycs50/ccb/internal/listcmd"
	"github.com/nikitaycs50/ccb/internal/restore"
	"github.com/nikitaycs50/ccb/internal/ui"
	"github.com/nikitaycs50/ccb/internal/verify"
	"github.com/nikitaycs50/ccb/internal/version"
	"github.com/spf13/cobra"
)

var (
	outputDir     string
	userDir       string
	workspace     string
	globalOnly    bool
	yes           bool
	dryRun        bool
	verbose       bool
	noColor       bool
	noAutoClose   bool
	revealFinder  bool
	noReveal      bool
	olderThan     string
	missingOnly   bool
	backupFirst   = true
	noBackupFirst bool
	showAbout     bool
)

func main() {
	root := &cobra.Command{
		Use:           "ccb",
		Short:         "Cursor Context Backup — backup and restore Cursor context storage",
		Long:          "Cursor Context Backup (ccb) — safe backup, restore, and cleanup for Cursor composer/agent context stored in SQLite.\n\n" + version.Banner(),
		SilenceUsage:  true,
		SilenceErrors: true,
		RunE: func(cmd *cobra.Command, args []string) error {
			if showAbout {
				return about.Run()
			}
			return cmd.Help()
		},
	}

	root.Flags().BoolVar(&showAbout, "about", false, "explain what ccb is and how it works")

	root.PersistentFlags().BoolVarP(&verbose, "verbose", "v", false, "verbose output")
	root.PersistentFlags().StringVarP(&outputDir, "output", "o", "./ccb-backups", "output directory for backups")
	root.PersistentFlags().BoolVar(&noColor, "no-color", false, "disable colored output")

	root.PersistentPreRun = func(cmd *cobra.Command, args []string) {
		if noColor {
			ui.Disable()
		} else {
			ui.Refresh()
		}
	}

	root.AddCommand(
		backupCmd(),
		restoreCmd(),
		listCmd(),
		verifyCmd(),
		cleanCmd(),
		browseCmd(),
		aboutCmd(),
		versionCmd(),
	)

	ui.SetupCobra(root)

	if err := root.Execute(); err != nil {
		fmt.Fprintln(os.Stderr, ui.ErrorMsg(err.Error()))
		os.Exit(1)
	}
}

func backupCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "backup",
		Short: "Create a compressed backup of Cursor context storage",
		RunE: func(cmd *cobra.Command, args []string) error {
			_, err := backup.Run(backup.Options{
				OutputDir:  outputDir,
				UserDir:    userDir,
				Workspace:  workspace,
				GlobalOnly: globalOnly,
				Yes:        yes,
				DryRun:     dryRun,
				Verbose:    verbose,
				Reveal:     revealFinder,
				NoReveal:   noReveal,
			})
			return err
		},
	}
	cmd.Flags().StringVar(&userDir, "user-dir", "", "override Cursor User directory")
	cmd.Flags().StringVarP(&workspace, "workspace", "w", "", "limit to one workspace (hash or project path)")
	cmd.Flags().BoolVar(&globalOnly, "global-only", false, "backup global storage only")
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "skip confirmation prompts")
	cmd.Flags().BoolVar(&dryRun, "dry-run", false, "show plan without writing")
	cmd.Flags().BoolVar(&revealFinder, "reveal", false, "reveal backup in Finder when done (macOS)")
	cmd.Flags().BoolVar(&noReveal, "no-reveal", false, "do not offer to reveal backup in Finder (macOS)")
	return cmd
}

func restoreCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "restore <zip-or-dir>",
		Short: "Restore Cursor context storage from a backup zip",
		Long:  "Overwrite live Cursor storage from a backup archive.\n\nArgument: path to a ccb-*.zip file, or a directory (uses the newest ccb-*.zip inside).",
		Example: strings.TrimSpace(`
ccb restore ./ccb-backups/ccb-myhost-20260803-142200.zip
ccb restore ./ccb-backups/
ccb restore ~/Backups/cursor/ccb-myhost-20260803-142200.zip -y
`),
		Args: exactArgsHint(1, "<zip-or-dir>  path to backup .zip or folder containing ccb-*.zip",
			"ccb restore ./ccb-backups/ccb-myhost-20260803-142200.zip",
			"ccb restore ./ccb-backups/",
		),
		RunE: func(cmd *cobra.Command, args []string) error {
			return restore.Run(restore.Options{
				ZipPath:     args[0],
				OutputDir:   outputDir,
				UserDir:     userDir,
				GlobalOnly:  globalOnly,
				Workspace:   workspace,
				Yes:         yes,
				DryRun:      dryRun,
				NoAutoClose: noAutoClose,
				Verbose:     verbose,
			})
		},
	}
	cmd.Flags().StringVar(&userDir, "user-dir", "", "override Cursor User directory to restore into")
	cmd.Flags().StringVarP(&workspace, "workspace", "w", "", "restore one workspace only")
	cmd.Flags().BoolVar(&globalOnly, "global-only", false, "restore global storage only")
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "skip confirmation prompts")
	cmd.Flags().BoolVar(&dryRun, "dry-run", false, "show plan without writing")
	cmd.Flags().BoolVar(&noAutoClose, "no-auto-close", false, "do not offer to quit Cursor")
	return cmd
}

func listCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "list <zip-or-dir>",
		Short: "List backup archive contents",
		Long:  "Print manifest summary for one or more backup archives.\n\nArgument: path to a ccb-*.zip file, or a directory of ccb-*.zip files.",
		Example: strings.TrimSpace(`
ccb list ./ccb-backups/
ccb list ./ccb-backups/ccb-myhost-20260803-142200.zip
ccb list ~/Backups/cursor/
`),
		Args: exactArgsHint(1, "<zip-or-dir>  path to backup .zip or folder containing ccb-*.zip",
			"ccb list ./ccb-backups/",
			"ccb list ./ccb-backups/ccb-myhost-20260803-142200.zip",
		),
		RunE: func(cmd *cobra.Command, args []string) error {
			return listcmd.Run(args[0])
		},
	}
}

func verifyCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "verify <zip>",
		Short: "Verify backup zip integrity and database health",
		Long:  "Check zip CRC, SQLite integrity, and schema for a single backup archive.\n\nArgument: path to one ccb-*.zip file (not a directory).",
		Example: strings.TrimSpace(`
ccb verify ./ccb-backups/ccb-myhost-20260803-142200.zip
ccb verify ~/Backups/cursor/ccb-myhost-20260803-142200.zip
`),
		Args: exactArgsHint(1, "<zip>  path to one backup .zip file",
			"ccb verify ./ccb-backups/ccb-myhost-20260803-142200.zip",
		),
		RunE: func(cmd *cobra.Command, args []string) error {
			return verify.Run(args[0])
		},
	}
}

func cleanCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "clean",
		Short: "Remove stale workspace storage (never touches global)",
		RunE: func(cmd *cobra.Command, args []string) error {
			_, err := clean.Run(clean.Options{
				UserDir:     userDir,
				OutputDir:   outputDir,
				OlderThan:   olderThan,
				MissingOnly: missingOnly,
				BackupFirst: backupFirst,
				Yes:         yes,
				DryRun:      dryRun,
				Verbose:     verbose,
			})
			return err
		},
	}
	cmd.Flags().StringVar(&userDir, "user-dir", "", "override Cursor User directory")
	cmd.Flags().StringVar(&olderThan, "older-than", "", "age threshold: 3m, 6m, 12m, or Nd (required)")
	cmd.Flags().BoolVar(&missingOnly, "missing-only", false, "include workspaces whose project folder no longer exists")
	cmd.Flags().BoolVar(&backupFirst, "backup-first", true, "backup each candidate before deleting")
	cmd.Flags().BoolVar(&noBackupFirst, "no-backup-first", false, "disable backup-first (requires extra confirmation)")
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "skip confirmation prompts")
	cmd.Flags().BoolVar(&dryRun, "dry-run", false, "list candidates only")
	cmd.PreRunE = func(cmd *cobra.Command, args []string) error {
		if noBackupFirst {
			backupFirst = false
		}
		return nil
	}
	return cmd
}

func browseCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "browse",
		Short: "Browse live workspace storage (interactive TUI)",
		Long: strings.TrimSpace(`
Interactive MC-style browser for Cursor workspaceStorage/<hash>/ folders.
Inspect stats and files, multi-select entries, and delete unused workspaces.
Never touches global storage.

Examples:
  ccb browse
  ccb browse --missing-only
  ccb browse --dry-run
  ccb browse --user-dir ~/Library/Application\\ Support/Cursor/User
`),
		RunE: func(cmd *cobra.Command, args []string) error {
			return browse.Run(browse.Options{
				UserDir:     userDir,
				OutputDir:   outputDir,
				MissingOnly: missingOnly,
				BackupFirst: backupFirst,
				Yes:         yes,
				DryRun:      dryRun,
			})
		},
	}
	cmd.Flags().StringVar(&userDir, "user-dir", "", "override Cursor User directory")
	cmd.Flags().BoolVar(&missingOnly, "missing-only", false, "only workspaces whose project path is gone")
	cmd.Flags().BoolVar(&backupFirst, "backup-first", true, "backup each workspace before deleting")
	cmd.Flags().BoolVar(&noBackupFirst, "no-backup-first", false, "disable backup-first (requires extra confirmation)")
	cmd.Flags().BoolVarP(&yes, "yes", "y", false, "skip delete confirmation in TUI")
	cmd.Flags().BoolVar(&dryRun, "dry-run", false, "delete plan only, no removal")
	cmd.PreRunE = func(cmd *cobra.Command, args []string) error {
		if noBackupFirst {
			backupFirst = false
		}
		return nil
	}
	return cmd
}

func aboutCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "about",
		Short: "Explain what ccb is and how it works",
		Long:  "Print the tool story: why ccb exists, how Cursor stores context, commands, and safety model.",
		RunE: func(cmd *cobra.Command, args []string) error {
			return about.Run()
		},
	}
}

func versionCmd() *cobra.Command {
	return &cobra.Command{
		Use:   "version",
		Short: "Print version and copyright",
		Run: func(cmd *cobra.Command, args []string) {
			ui.PrintVersion("ccb", version.Version, version.Banner())
		},
	}
}
