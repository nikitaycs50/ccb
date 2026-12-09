use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

const ABOUT: &str = "ccb — Claude Context Backup. Back up, restore, browse and clean up Claude Code context \
(projects, sessions, memory, checkpoints). Also supports Grok and Cursor (`ccb grok …`).";

const AFTER: &str = "\
Sources:
  Claude Code (default)   ~/.claude or $CLAUDE_CONFIG_DIR
  Grok / Cursor           ccb grok <command>   (alias: ccb cursor)

Examples:
  ccb backup -y                         back up all Claude Code context
  ccb backup --project my-app --since 7d
  ccb browse                            interactive browser (TUI)
  ccb restore ~/ccb-backups/claude      restore (merge) from the newest backup
  ccb prune --missing-only --dry-run    find projects whose folder is gone
  ccb grok backup -y                    1.x-compatible Grok/Cursor backup

Docs: https://github.com/nikitaycs50/ccb";

#[derive(Parser, Debug)]
#[command(name = "ccb", version, about = ABOUT, after_help = AFTER, propagate_version = true, disable_version_flag = false)]
pub struct Cli {
    #[command(flatten)]
    pub g: Global,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Args, Debug, Clone, Default)]
pub struct Global {
    /// Claude Code data dir (default: $CLAUDE_CONFIG_DIR or ~/.claude)
    #[arg(long, global = true, value_name = "PATH")]
    pub claude_dir: Option<PathBuf>,
    /// Backup directory (default: ~/ccb-backups/<source>)
    #[arg(short, long, global = true, value_name = "DIR")]
    pub output: Option<PathBuf>,
    /// Answer yes to confirmations (destructive ones still ask unless --force)
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
    /// Also skip required confirmations (non-interactive destructive runs)
    #[arg(long, global = true)]
    pub force: bool,
    /// Show the plan without writing anything
    #[arg(long, global = true)]
    pub dry_run: bool,
    /// More output (repeatable)
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,
    /// Only errors and the final result
    #[arg(short, long, global = true)]
    pub quiet: bool,
    /// Machine-readable output (one JSON document on stdout)
    #[arg(long, global = true)]
    pub json: bool,
    /// Disable colors
    #[arg(long, global = true)]
    pub no_color: bool,
    /// Config file (default: ~/.config/ccb/config.toml)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    #[command(flatten)]
    Claude(ClaudeCmd),
    /// Claude Code commands, explicitly (same as unprefixed unless default_source = "grok")
    #[command(name = "claude", subcommand)]
    ClaudeNs(ClaudeCmd),
    /// Grok / Cursor commands (1.x-compatible)
    #[command(name = "grok", visible_alias = "cursor", subcommand)]
    Grok(GrokCmd),
    /// Install, inspect or remove a scheduled daily backup
    Schedule(ScheduleArgs),
    /// Roll back (or finalize) an interrupted restore/prune
    Recover(RecoverArgs),
    /// Print version
    Version {
        /// Print as JSON
        #[arg(long)]
        json: bool,
    },
    /// About ccb
    About,
    /// Print shell completions
    Completions { shell: clap_complete::Shell },
    /// Print or write the man page
    Man {
        /// Write ccb.1 into this directory instead of stdout
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
    },
}

/// 1.x-only flags, accepted and rejected with a hint on Claude commands.
#[derive(Args, Debug, Clone, Default)]
pub struct LegacyFlags {
    #[arg(long, hide = true)]
    pub global_only: bool,
    #[arg(short = 'w', long = "workspace", hide = true, value_name = "SEL")]
    pub workspace: Option<String>,
    #[arg(long, hide = true, value_name = "DIR")]
    pub user_dir: Option<PathBuf>,
    #[arg(long, hide = true)]
    pub no_auto_close: bool,
    #[arg(long, hide = true)]
    pub reveal: bool,
    #[arg(long, hide = true)]
    pub no_reveal: bool,
}

impl LegacyFlags {
    pub fn used(&self) -> Option<&'static str> {
        if self.global_only {
            Some("--global-only")
        } else if self.workspace.is_some() {
            Some("--workspace")
        } else if self.user_dir.is_some() {
            Some("--user-dir")
        } else if self.no_auto_close {
            Some("--no-auto-close")
        } else {
            None
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ClaudeCmd {
    /// Back up Claude Code context to a .tar.zst archive
    Backup(BackupArgs),
    /// Restore from an archive (merge by default; Grok zips are detected)
    Restore(RestoreArgs),
    /// List archives in a directory, or the contents of one archive
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Verify an archive (hashes, frames, JSONL; Grok zips: CRC, SHA-256, SQLite)
    Verify(VerifyArgs),
    /// Interactive browser (TUI)
    Browse(BrowseArgs),
    /// Delete old or orphaned projects/sessions (backup first)
    Prune(PruneArgs),
    /// Alias of `prune` (1.x name)
    #[command(hide = true)]
    Clean(PruneArgs),
    /// Health report: retention risk, backups, sizes, live sessions
    Doctor(DoctorArgs),
    /// Export a session as Markdown or JSON
    Export(ExportArgs),
}

#[derive(Args, Debug, Clone)]
pub struct BackupArgs {
    /// Only these projects (path, name, encoded dir, or substring:TEXT); repeatable
    #[arg(short, long, value_name = "SEL")]
    pub project: Vec<String>,
    /// Only these sessions (id or unique prefix); repeatable
    #[arg(short, long, value_name = "ID")]
    pub session: Vec<String>,
    /// Only these kinds: transcripts, memory, file-history, history, todos, plans, paste-cache, session-env, config
    #[arg(long, value_name = "KIND")]
    pub only: Vec<String>,
    /// Only files changed since DUR (7d), DATE (2026-12-01) or `last` backup
    #[arg(long, value_name = "WHEN")]
    pub since: Option<String>,
    /// Include user config (settings.json, CLAUDE.md, agents, commands, skills, …)
    #[arg(long)]
    pub with_config: bool,
    /// Include ~/.claude.json app state (secrets redacted)
    #[arg(long)]
    pub with_app_state: bool,
    /// Do not redact ~/.claude.json (asks for confirmation)
    #[arg(long, requires = "with_app_state")]
    pub no_redact: bool,
    /// Add unknown top-level entries matching GLOB
    #[arg(long, value_name = "GLOB")]
    pub include: Vec<String>,
    /// Skip paths matching GLOB (relative to the Claude dir)
    #[arg(long, value_name = "GLOB")]
    pub exclude: Vec<String>,
    /// zstd level 1–19
    #[arg(long, value_parser = clap::value_parser!(i32).range(1..=19))]
    pub level: Option<i32>,
    /// Worker threads (default: all cores)
    #[arg(long)]
    pub threads: Option<usize>,
    /// In-flight memory budget (default 256mb)
    #[arg(long, value_name = "SIZE")]
    pub mem: Option<String>,
    /// Rotate old backups: N, DUR or N,DUR (e.g. 14,30d)
    #[arg(long, value_name = "POLICY")]
    pub keep: Option<String>,
    /// Skip the post-write verification
    #[arg(long)]
    pub no_verify: bool,
    /// Archive file name stem
    #[arg(long, value_name = "STEM")]
    pub name: Option<String>,
    #[command(flatten)]
    pub legacy: LegacyFlags,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum SourceArg {
    Claude,
    Grok,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ModeArg {
    Merge,
    Overwrite,
    Mirror,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ConflictArg {
    Skip,
    KeepBoth,
    Overwrite,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum MtimeArg {
    Auto,
    Preserve,
    Touch,
}

#[derive(Args, Debug, Clone)]
pub struct RestoreArgs {
    /// Archive file, or a directory (newest full backup)
    pub archive: PathBuf,
    /// Force the archive source when a directory holds both
    #[arg(long, value_enum)]
    pub source: Option<SourceArg>,
    /// Restore into another Claude dir
    #[arg(long, value_name = "ROOT")]
    pub to: Option<PathBuf>,
    /// merge (default, never loses data) · overwrite · mirror (also deletes)
    #[arg(long, value_enum, default_value = "merge")]
    pub mode: ModeArg,
    /// Only these projects from the archive (path, name, encoded dir); repeatable
    #[arg(short, long, value_name = "SEL")]
    pub project: Vec<String>,
    /// Only these sessions (id or unique prefix); repeatable
    #[arg(short, long, value_name = "ID")]
    pub session: Vec<String>,
    /// Only these kinds (transcripts, memory, file-history, history, …)
    #[arg(long, value_name = "KIND")]
    pub only: Vec<String>,
    /// Move projects: OLD=NEW path prefix (repeatable)
    #[arg(long, value_name = "OLD=NEW")]
    pub remap: Vec<String>,
    /// Move by encoded dir: OLDENC=NEWENC
    #[arg(long, value_name = "OLD=NEW")]
    pub remap_dir: Vec<String>,
    /// Also rewrite "cwd" inside restored transcripts
    #[arg(long)]
    pub rewrite_cwd: bool,
    /// When live and archived copies have both changed: skip (keep live), keep-both, overwrite
    #[arg(long, value_enum, default_value = "skip")]
    pub on_conflict: ConflictArg,
    /// auto (refresh files Claude Code would delete) · preserve · touch
    #[arg(long, value_enum, default_value = "auto")]
    pub mtime: MtimeArg,
    /// Skip the safety archive (asks for confirmation)
    #[arg(long)]
    pub no_safety: bool,
    /// Fail instead of skipping live sessions
    #[arg(long)]
    pub strict: bool,
    /// When given a directory, also consider partial/safety archives
    #[arg(long)]
    pub any_kind: bool,
    /// Grok: restore global storage only
    #[arg(long)]
    pub global_only: bool,
    /// Grok: one workspace (hash or project path)
    #[arg(short = 'w', long = "workspace", value_name = "SEL")]
    pub workspace: Option<String>,
    /// Grok: User dir to restore into
    #[arg(long, value_name = "DIR")]
    pub user_dir: Option<PathBuf>,
    /// Grok: do not offer to quit the app
    #[arg(long)]
    pub no_auto_close: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ListArgs {
    /// Archive or directory (default: the backup directory)
    pub path: Option<PathBuf>,
    /// Show sessions with titles
    #[arg(long)]
    pub sessions: bool,
    /// Show every file
    #[arg(long)]
    pub files: bool,
    /// List live Claude Code projects instead of archives
    #[arg(long)]
    pub live: bool,
}

#[derive(Args, Debug, Clone)]
pub struct VerifyArgs {
    /// Archive (default: newest in the backup directory)
    pub archive: Option<PathBuf>,
    /// Skip per-line JSON checks (Claude) / SQLite checks (Grok)
    #[arg(long)]
    pub fast: bool,
}

#[derive(Args, Debug, Clone)]
pub struct BrowseArgs {
    /// Start on this source
    #[arg(long, value_enum)]
    pub source: Option<SourceArg>,
    /// Open an archive instead of live data
    #[arg(long, value_name = "PATH")]
    pub archive: Option<PathBuf>,
    /// Start filtered to projects whose folder is missing
    #[arg(long)]
    pub missing_only: bool,
    /// Start on this project
    #[arg(short, long, value_name = "SEL")]
    pub project: Option<String>,
    /// Theme: auto, dark, light, high-contrast, mono
    #[arg(long)]
    pub theme: Option<String>,
    /// Disable mouse support
    #[arg(long)]
    pub no_mouse: bool,
    #[command(flatten)]
    pub legacy: LegacyFlags,
}

#[derive(Args, Debug, Clone)]
pub struct PruneArgs {
    /// Projects whose folder no longer exists
    #[arg(long)]
    pub missing_only: bool,
    /// Last activity older than DUR (e.g. 90d, 6m, 1y)
    #[arg(long, value_name = "DUR")]
    pub older_than: Option<String>,
    /// Bigger than SIZE (e.g. 500mb)
    #[arg(long, value_name = "SIZE")]
    pub larger_than: Option<String>,
    /// Limit to these projects (also allows pruning the current one)
    #[arg(short, long, value_name = "SEL")]
    pub project: Vec<String>,
    /// Match ANY criterion instead of ALL
    #[arg(long)]
    pub any: bool,
    /// Prune individual sessions instead of whole projects
    #[arg(long)]
    pub sessions: bool,
    /// Back up before deleting (default)
    #[arg(long, overrides_with = "no_backup_first")]
    pub backup_first: bool,
    /// Delete without a backup (asks for confirmation)
    #[arg(long)]
    pub no_backup_first: bool,
    #[command(flatten)]
    pub legacy: LegacyFlags,
}

#[derive(Args, Debug, Clone)]
pub struct DoctorArgs {
    /// claude, grok or all
    #[arg(long, default_value = "claude")]
    pub source: String,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormat {
    Md,
    Json,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ToolsArg {
    Full,
    Summary,
    None,
}

#[derive(Args, Debug, Clone)]
pub struct ExportArgs {
    /// SESSION-ID (live) or ARCHIVE:SESSION-ID
    pub session: String,
    /// Markdown (readable) or JSON (normalized messages)
    #[arg(long, value_enum, default_value = "md")]
    pub format: ExportFormat,
    /// Tool calls: full (inputs and outputs), summary (one line each), none
    #[arg(long, value_enum, default_value = "summary")]
    pub tools: ToolsArg,
    /// Include thinking blocks
    #[arg(long)]
    pub thinking: bool,
    /// Write to FILE instead of stdout
    #[arg(short = 'f', long = "file", value_name = "FILE")]
    pub file: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum GrokCmd {
    /// Back up Grok/Cursor context (1.x-compatible zip)
    Backup(GrokBackupArgs),
    /// Restore from a zip (or the newest ccb-*.zip in a directory)
    Restore(GrokRestoreArgs),
    /// List archives or one archive's contents
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Verify a zip (CRC, SHA-256, SQLite integrity and schema)
    Verify(VerifyArgs),
    /// 1.x clean: --older-than required, OR --missing-only; per-item backups
    Clean(GrokCleanArgs),
    /// Delete workspaces matching ALL criteria (backup first)
    Prune(GrokPruneArgs),
    /// Interactive browser on the Grok tab
    Browse(GrokBrowseArgs),
    /// Detection and health report
    Doctor,
}

#[derive(Args, Debug, Clone)]
pub struct GrokSel {
    /// Grok/Cursor User dir (default: auto-detect Grok, then Cursor)
    #[arg(long, value_name = "DIR")]
    pub user_dir: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct GrokBackupArgs {
    #[command(flatten)]
    pub sel: GrokSel,
    /// Back up global storage only
    #[arg(long)]
    pub global_only: bool,
    /// Back up one workspace (hash or project path)
    #[arg(short = 'w', long = "workspace", value_name = "SEL")]
    pub workspace: Option<String>,
    /// Reveal the archive in Finder (macOS)
    #[arg(long)]
    pub reveal: bool,
    /// Do not reveal the archive (1.x compatibility; the default)
    #[arg(long)]
    pub no_reveal: bool,
}

#[derive(Args, Debug, Clone)]
pub struct GrokRestoreArgs {
    /// Zip file, or a directory (newest ccb-*.zip)
    pub archive: PathBuf,
    #[command(flatten)]
    pub sel: GrokSel,
    /// Restore global storage only
    #[arg(long)]
    pub global_only: bool,
    /// Restore one workspace (hash or project path)
    #[arg(short = 'w', long = "workspace", value_name = "SEL")]
    pub workspace: Option<String>,
    /// Do not offer to quit Grok/Cursor before restoring
    #[arg(long)]
    pub no_auto_close: bool,
}

#[derive(Args, Debug, Clone)]
pub struct GrokCleanArgs {
    #[command(flatten)]
    pub sel: GrokSel,
    /// 3m, 6m, 12m or Nd (required)
    #[arg(long, value_name = "DUR", required = true)]
    pub older_than: String,
    /// Also match workspaces whose project folder is missing (OR)
    #[arg(long)]
    pub missing_only: bool,
    /// Back up each workspace before deleting (default)
    #[arg(long, overrides_with = "no_backup_first")]
    pub backup_first: bool,
    /// Delete without a backup (asks for confirmation)
    #[arg(long)]
    pub no_backup_first: bool,
}

#[derive(Args, Debug, Clone)]
pub struct GrokPruneArgs {
    #[command(flatten)]
    pub sel: GrokSel,
    /// Workspaces whose project folder no longer exists
    #[arg(long)]
    pub missing_only: bool,
    /// Last used longer ago than DUR (e.g. 90d, 6m)
    #[arg(long, value_name = "DUR")]
    pub older_than: Option<String>,
    /// Bigger than SIZE (e.g. 200mb)
    #[arg(long, value_name = "SIZE")]
    pub larger_than: Option<String>,
    /// Match ANY criterion instead of ALL
    #[arg(long)]
    pub any: bool,
    /// Delete without a backup (asks for confirmation)
    #[arg(long)]
    pub no_backup_first: bool,
}

#[derive(Args, Debug, Clone)]
pub struct GrokBrowseArgs {
    #[command(flatten)]
    pub sel: GrokSel,
    /// Start filtered to workspaces whose folder is missing
    #[arg(long)]
    pub missing_only: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ScheduleArgs {
    /// install | status | remove
    pub action: String,
    /// daily (default) or hourly
    #[arg(long, default_value = "daily")]
    pub every: String,
    /// Which source to back up
    #[arg(long, value_enum, default_value = "claude")]
    pub source: SourceArg,
    /// Extra backup flags after `--`
    #[arg(last = true)]
    pub backup_flags: Vec<String>,
}

#[derive(Args, Debug, Clone)]
pub struct RecoverArgs {
    /// Journal id (omit to list interrupted operations)
    pub id: Option<String>,
    /// Undo the partial changes (default)
    #[arg(long, conflicts_with = "resume")]
    pub rollback: bool,
    /// Keep what was written and finalize
    #[arg(long)]
    pub resume: bool,
}
