# TUI spec: `ccb browse` (2.0.0)

| | |
|---|---|
| **Status** | Draft for review. No code has been written yet. |
| **Date** | 2026-12-09 |
| **Related** | [PRD.md §7.5](PRD.md) (requirements) · [TRD.md §14](TRD.md) (engineering decisions) |
| **Priority** | P0 for 2.0.0. The TUI is the product's front door, not an add-on. |

---

## 1. Vision

`ccb browse` should be the best way to see, read, protect and tidy your coding-agent context, and it should be quicker than doing any of that by hand in `~/.claude`.

It should feel like the best terminal tools: as **instant** as a file manager, as **discoverable** as an app with a command palette, as **safe** as a tool that always shows the plan first, and as **calm** as a UI that only moves when something changes.

### 1.1 Principles

1. **Instant.** The first frame appears in ≤ 100 ms whatever the data size. Nothing blocks input. Expensive data fills in progressively and visibly.
2. **Keyboard-first, mouse-complete.** Every action has a key; everything clickable can also be clicked.
3. **Discoverable.** A context-aware hint footer, a `?` overlay that can be searched, and a command palette listing every action with its key. Users should never need the docs.
4. **Plan, then act.** Every mutation (delete, prune, restore, backup) shows the exact plan in a modal before it runs, runs as a background job, and can be undone where possible.
5. **Honest state.** Live sessions, retention risk, dry-run mode, missing paths and unverified archives are always visible. Every signal uses a glyph and text, never color alone.
6. **Same engine as the CLI.** The TUI never implements business logic, so TUI and CLI results are identical (TRD §14).
7. **Respect the terminal.** Works over SSH, in tmux, in 16-color terminals, without Nerd Fonts, and in monochrome. Never leaves the terminal broken.

### 1.2 Bar we hold ourselves to

We study patterns from widely loved TUIs (lazygit's contextual panels and keybinding footer, yazi's speed and previews, k9s's resource drill-down, helix's command palette and fuzzy picker, btop's information density) and set measurable targets (§9). We borrow interaction patterns, not looks.

---

## 2. Information architecture

```
ccb browse
├── [1] Overview          dashboard for the active source
├── [2] Projects          Claude: projects → sessions → transcript      Grok: workspaces → files
├── [3] Archives          backups on disk → archive contents → restore plan
└── [4] Jobs              running and finished background jobs (backup, restore, prune, verify, export)

Overlays (any screen): Command palette (:), Help (?), Action menu (.), Filter (/), Confirm, Toast
Source switcher: ` or Ctrl-T (or click the tab) toggles Claude ↔ Grok (when Grok or Cursor data exists)
```

- **Shell layout:** top bar (source tabs, screen tabs, breadcrumbs, mode badges, job indicator), main area, and one footer line of context hints. The status/toast line appears above the footer only when needed.
- **Navigation is a stack.** Enter drills in, Esc or Backspace goes back. Breadcrumbs show the stack and are clickable. `1`–`4` jump to screens and keep each screen's stack.
- **Start screen:** Projects (Claude) by default. `--source grok` starts on Grok, and `--archive <path>` starts inside that archive. Configurable with `tui.start = "overview" | "projects" | "archives"`.

---

## 3. Screens

Mockups are 120×32 with the dark theme. `▌` marks focus; `◆` marks a selected item.

### 3.1 Projects (Claude)

```
 ccb  ◉ Claude Code  ○ Grok        1 Overview  2 Projects  3 Archives  4 Jobs          ⟳ indexing 62%   ⚑ DRY-RUN
 Projects › ~/src/app
┌ Projects (31) · size ↓ ─────────────────────┐┌ Sessions (37) · last ↓ ─────────────────┐┌ Details ─────────────────────┐
│▌◆ ~/src/app                  512 MB  2h ago ││▌ Fix flaky login test   ● live  12m ago ││ Path   /Users/alice/src/app  │
│ ◆ ~/old/proto  ✗ missing      88 MB  4mo    ││  Refactor auth middleware      1d ago   ││ Dir    -Users-alice-src-app  │
│   ~/work/api                   41 MB  3d ago ││  Migrate to Postgres 17  ⏳ 4d    27d    ││ Sessions 37 · 2 live         │
│   ~/src/…/very/long/path/tool  12 MB  6d ago ││  Investigate memory leak        28d    ││ Subagents 61 · Memory 6      │
│   ? unknown (-Users-x-tmp-a)    3 MB  2mo    ││  …                                      ││ Checkpoints 14 MB            │
│                                             ││                                         ││ First 2026-03-02             │
│                                             ││                                         ││ Last  2026-12-09 10:41       │
│                                             ││                                         ││ ⏳ 3 sessions deleted by      │
│  ↓ 26 more                                  ││  ↓ 33 more                              ││   retention within 7 days    │
└─────────────────────────────────────────────┘└─────────────────────────────────────────┘└──────────────────────────────┘
 2 selected · 600 MB │ ⏎ open  space select  / filter  s/t/p sort  b backup  d delete  o resume  . actions  ? help  q quit
```

- **Three panes at ≥ 160 columns:** projects | sessions of the focused project | details. Two panes at 100–159 (details stack under sessions). Compact two-pane layout at 60–99. Single pane at < 60, where Tab cycles panes. Below 40×12 the TUI shows "Terminal too small (need 40×12)" and nothing else.
- **Columns:** label (middle-ellipsis for paths: `~/src/…/tool`), size (right-aligned, binary units), last activity (relative, with absolute time in Details), and badges.
- **Badges** (glyph and word, with ASCII fallbacks): `✗ missing` (path gone), `? unknown` (path can't be resolved), `● live` (running Claude Code session), `⏳ Nd` (retention: deleted in N days), `⚠` (index error, details on hover or in the Details pane).
- **Progressive fill:** sizes and session counts come from the fast walk (≤ 100 ms). Titles and counts stream in from the index (`⟳ indexing 62%` in the top bar). Unindexed cells show a dim `…` and never a spinner per row.
- **Live refresh:** a `notify` watcher updates rows when transcripts change (debounced 250 ms). The cursor and selection stay on the same item (stable ids), never on the same row index.

### 3.2 Sessions (focused list; Enter on a project)

The session list fills the main area. Columns: title (custom > AI > first prompt), started, last, duration, messages (user/assistant), tool calls, subagents, size, branch and badges. The details pane shows the id (with `y` to copy), the Claude Code version, lineage (`continued in …` / `derived from …`, clickable), file-history size, and linked files (todos, session-env).

### 3.3 Transcript viewer (Enter on a session)

```
 Projects › ~/src/app › Fix flaky login test                                       ● live · read-only · 1,234 records
┌ Outline ──────────────┐┌─────────────────────────────────────────────────────────────────────────────────────────────┐
│▌10:02 the login test… ││ ▍you  10:02                                                                                 │
│ 10:09 now run it 20x  ││   the login test fails about 1 in 5 runs on CI, can you find out why?                       │
│ 10:31 ship it         ││                                                                                             │
│                       ││ ▍claude  10:02 · opus · 14s                                                                  │
│                       ││   I'll start by looking at the test and the auth fixture.                                   │
│                       ││   ▸ Read  tests/login.spec.ts                                   0.1s · 212 lines           │
│                       ││   ▸ Bash  npm test -- login --repeat 20                         38s · exit 1               │
│                       ││   ▾ Edit  src/auth/session.ts                                                               │
│                       ││     @@ -41,7 +41,9 @@                                                                       │
│                       ││     -   const token = await cache.get(userId)                                               │
│                       ││     +   const token = await cache.get(userId, { fresh: true })                              │
│                       ││   ▸ Agent  Explore: "find other cache reads"            subagent · 22 records  ⏎ open       │
│                       ││   The flake was a stale cache read; the fix forces a fresh token.                           │
└───────────────────────┘└─────────────────────────────────────────────────────────────────────────────────────────────┘
 ]/[ next/prev prompt  space expand  T thinking  / search  n/N  y copy  e export  o resume  E $PAGER  esc back
```

- **Rendering.** Prose is rendered as Markdown (`pulldown-cmark`): headings, lists, emphasis, links (as OSC 8 hyperlinks where supported) and tables. Code blocks are syntax-highlighted with `syntect`. Speaker gutters `▍you` / `▍claude` are shown in role colors, with timestamps, model, and turn duration.
- **Tool calls** are collapsed to one line: tool, primary argument, duration, outcome. `space` or click expands them. `Edit`/`Write` show a **colored unified diff**. `Bash` shows the command and the output, truncated to 20 lines with "show all". `Read` shows the path and line count. MCP tools show the server, tool and a summary of arguments. Large tool results stored in `tool-results/` load on demand.
- **Subagents.** `Agent`/`Task` calls link to the subagent transcript. Enter pushes it onto the stack and breadcrumbs show the depth.
- **Thinking** blocks are hidden by default; `T` toggles them, and the setting is saved. **Images** show as `[image · png · 1024×768 · 182 KB]` placeholders; `E` opens the external viewer.
- **Navigation:** `]`/`[` next or previous user prompt; the outline pane lists every user prompt (toggle with `O`); `g`/`G` top or bottom; `/` searches inside the session with incremental highlighting; `n`/`N` next or previous match; `:<n>` goes to record n.
- **Scale:** the viewer opens 60 MB sessions with the first screen in ≤ 300 ms. It uses a line-offset index (built with `memchr` while scanning; cached) and decodes and lays out only the records in view plus a ±2 screen margin. Wrapping is recomputed lazily on resize.
- **Read-only, always.** A live session shows `● live` and follows new records with tail mode (`F` toggles it).

### 3.4 Overview (dashboard)

```
┌ Claude Code · ~/.claude · v2.3.1 ───────────────────────────────────────────────────────────────────────────────┐
│ Storage 1.9 GB  ███████████████████████████████░░░░░  transcripts 1.4G · file-history 310M · memory 2M · other  │
│ Projects 31 (2 missing, 1 unknown) · Sessions 412 (2 live) · Subagents 960                                       │
│                                                                                                                  │
│ Retention  cleanupPeriodDays = 30                    Last backup  ccb-claude-mbp-20261208-0300  · 1d ago · ✓    │
│   today ▏      3 days ▏▏▏    7 days ▏▏▏▏▏▏ (9)       Schedule     daily 03:00 (launchd) · next in 16h            │
│   ⚠ 9 sessions will be deleted within 7 days — b to back up now, or raise cleanupPeriodDays                     │
│                                                                                                                  │
│ Largest projects                          Activity (sessions/day, 90d)                                           │
│   ~/src/app        ██████████ 512 MB      ▁▂▁▃▅▂▁▁▄▆▇▅▂▁▂▃▅▆▄▂▁▁▂▅▇█▆▃▂▁▃▄▆▅▃▂▁▂▃▄▅▆▅▄▃▂▁▂▃▅▆▇▆▅▃▂▁▂▃▄▅▆▅▃▂▁         │
│   ~/old/proto ✗    ██ 88 MB                                                                                      │
│ Quick actions: b backup now · p prune missing (2) · v verify last backup · S schedule daily                      │
└──────────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

All `doctor` information is shown in a visual form, and every warning links to the action that fixes it.

### 3.5 Archives

- **Archive list.** Every archive in the output dirs (`~/ccb-backups/{claude,grok}`, plus `--archive` paths and extra dirs from config): name, kind (full / partial / pre-restore / prune / 1.x zip), source, created, host, projects or workspaces, sessions, size, and verify status (`✓ verified 2d ago` cached by archive SHA-256, `? unverified`, `✗ failed`). Actions: `v` verify (job), `d` delete archive file (confirm), `y` copy path.
- **Archive contents** (Enter). The archive's projects and sessions are read **from the manifest only**, so this is instant. Each session is compared with live data and badged `+ new` (not on disk), `= same`, `» newer in archive` (archive extends the live file), `« newer live`, or `≠ conflict`. Filter, select, and preview a session's transcript straight from the archive (frame-index seek; nothing is extracted to disk).
- **Restore plan** (`r` on a selection, or on the whole archive). A full-screen plan with one row per file group and the action colored: add / extend / identical / keep-live / conflict / skip-live / overwrite / delete. The header has toggles: mode (`m` cycles merge → overwrite → mirror), remap (`M` opens an editor, prefilled when the archive host's home dir differs from yours), mtime policy, and safety archive (on by default). The summary line matches the CLI plan exactly. `Enter` confirms and starts a job.
- Grok archives open the same way: global and workspaces, overwrite-only plan, 1.x semantics.

### 3.6 Jobs

A list of jobs with source, kind, target, state (queued, running, done, failed, cancelled, rolled back), a progress bar (bytes), MB/s, ETA and elapsed time. Enter shows the job log (the reporter event stream). `x` cancels; a cancelled restore rolls back. The top-bar job indicator (`⟳ backup 41%`) is visible on every screen. Jobs keep running while the user browses. Mutating jobs hold the mutate lock and run one at a time (queued); verify and export jobs run in parallel.

### 3.7 Grok tab

Grok uses the 1.x model inside the new shell:

- **Projects screen → Workspaces:** project path, size, last used, `✗ missing`. Details show the hash, created and last-used times, whether the project exists, and the file list, as in 1.x.
- A pinned **Global** row shows the global `state.vscdb` (size, modified, `● running` if Grok is open).
- **Actions:** backup (global, workspace or selection), delete with backup-first (1.x semantics), and restore from Grok archives (Archives screen).
- There is no transcript viewer: Grok context is not parsed (PRD non-goal).

---

## 4. Interaction model

### 4.1 Focus and selection

- One focused pane, with a highlighted border and title. Tab or Shift-Tab moves focus between the panes of the current screen. The source switch has its own key (`` ` `` or `Ctrl-T`), so the two never collide.

- **The cursor** is per list and stable by item id across sort, filter and refresh.
- **Selection** is per list and kept across filtering. Hidden selected items are counted in the footer ("2 selected · 1 hidden by filter"). `space` toggles, `a` selects all visible, `A` clears, `v` extends range selection (vim keymap: `V`), and shift-click selects a range.
- Actions apply to the selection if there is one, otherwise to the focused item. The confirm modal always lists the targets.

### 4.2 Filter, sort, search

- **`/` fuzzy filter** on the focused list (nucleo). Matches on label, path, title, id and branch. Matched characters are highlighted. Results update on each keystroke, with work off the UI thread and stale generations dropped. `Enter` keeps the filter; `Esc` clears it. Filter syntax extras: `!missing`, `!live`, `!risk`, `>100mb`, `<7d`, `branch:main`.
- **Sort:** `s` size, `t` last activity, `p` path or title (A→Z), `c` created. Pressing the same key again reverses the order. The current sort is shown in the pane title (`size ↓`).
- **Search inside a transcript:** `/` in the viewer. Cross-session full-text search is 2.1.

### 4.3 Command palette and action menu

- **`:` or `Ctrl-P` opens the command palette.** It fuzzy-matches every action that is available in the current context, shows each action's key, puts recently used actions first, and accepts arguments (`:backup --since last`, `:goto ~/src/app`, `:theme light`).
- **`.` or right-click opens the action menu** with the actions for the focused or selected items. It is the mouse-friendly way to discover what can be done.

### 4.4 Mouse

Click focuses and moves the cursor. Double-click opens. Ctrl- or Cmd-click toggles selection, and shift-click selects a range. The wheel scrolls the pane under the pointer. The scrollbar can be dragged. Breadcrumbs, tabs, badges (tooltip in the footer) and modal buttons are clickable. Mouse support can be turned off with `tui.mouse = false` or `--no-mouse`, which leaves the terminal's own text selection working.

### 4.5 External actions

| Key | Action |
|---|---|
| `o` | **Resume in Claude Code.** Suspend the TUI, run `claude --resume <session-id>` with cwd = project path, and return to the TUI when it exits. Disabled with a reason if the path is missing (suggests remap/restore) or the session is live elsewhere. |
| `E` | Open the transcript rendered as Markdown in `$PAGER` (`less -R`), or the raw JSONL in `$EDITOR` with `Shift-E`. |
| `f` | Reveal in Finder (macOS) or `xdg-open` the containing dir (Linux). |
| `y` / `Y` | Copy the id / the path to the clipboard with **OSC 52** (works over SSH and in tmux with `set-clipboard on`), falling back to `pbcopy`/`wl-copy`/`xclip`. |
| `e` | Export the session(s) to Markdown or JSON (job). Asks for the destination, defaulting to `~/ccb-backups/exports/`. |

---

## 5. Default keymap

The keymap is configurable through `[tui.keys]`. The `vim` and `emacs` presets change navigation only.

| Context | Keys | Action |
|---|---|---|
| Global | `1` `2` `3` `4` | Overview / Projects / Archives / Jobs |
| | `` ` `` or `Ctrl-T` | Switch source (Claude ↔ Grok) |
| | `Tab` / `Shift-Tab` | Next / previous pane |
| | `:` or `Ctrl-P` | Command palette |
| | `.` | Action menu |
| | `?` | Help overlay (searchable; lists only the keys valid here first) |
| | `r` | Rescan (`R` = full reindex) |
| | `q` / `Ctrl-C` | Quit (asks if a mutating job is running; jobs can continue in the background only if the process stays, so quitting cancels them, with rollback) |
| Lists | `j`/`k`, `↓`/`↑` | Move |
| | `PgDn`/`PgUp`, `Ctrl-D`/`Ctrl-U` | Page / half page |
| | `g`/`G`, `Home`/`End` | First / last |
| | `Enter` / `l` / `→` | Open (drill in) |
| | `Esc` / `h` / `←` / `Backspace` | Back |
| | `space`, `a`, `A`, `v` | Toggle / all visible / clear / range |
| | `/` | Filter |
| | `s` `t` `p` `c` | Sort by size / time / path-title / created |
| Actions | `b` | Back up selection (Claude: project or session scope; Grok: workspace or global) |
| | `d` | Delete selection (backup-first; confirm) |
| | `u` | Undo the last delete (while its toast or job entry is present) |
| | `o`, `E`, `f`, `y`, `Y`, `e` | §4.5 |
| Archives | `Enter`, `v`, `r`, `m`, `M`, `d` | Open / verify / restore plan / mode / remap / delete archive |
| Viewer | `]`/`[`, `space`, `T`, `O`, `F`, `/`, `n`/`N` | §3.3 |
| Jobs | `Enter`, `x` | Log / cancel |

The footer always shows the 6–9 most relevant keys for the focused context, and it adapts to the width.

---

## 6. Safety UX

- **Confirm modals** state exactly what will happen: count, bytes, target list (the first 5 plus "… and N more", scrollable), the backup-first destination, and warnings such as live sessions skipped or the project of the cwd. The default button is **Cancel** for destructive actions and **OK** for recommended ones (backup), mirroring the CLI's `[y/N]` / `[Y/n]`.
- **Dangerous variants** (delete without backup-first, mirror restore, no safety archive) require typing the count of affected items (for example `3`) into the modal. That works the same for single and multi-select, and is not undoable by an accidental `y`.
- **Undo.** Deletes are journaled renames until commit, and commit happens after a short grace period or when the TUI quits. A toast "Deleted 3 projects · 600 MB freed · backup prune-20261209-104455 · u undo" stays for 30 s. Undo after commit restores from the prune archive through a merge-restore job.
- **Dry-run.** `ccb browse --dry-run` shows a persistent `⚑ DRY-RUN` badge. Jobs run the full plan and print what they would have done.
- **Live and locked items** show `● live`. Actions that would write to them are disabled with the reason shown, never silently skipped.
- **Errors** appear as a modal with the error, the cause chain and the suggested next step, with the same wording as the CLI. Failed jobs keep their log.

---

## 7. Visual design

### 7.1 Tokens and themes

Semantic color tokens: `fg`, `fg.muted`, `bg`, `bg.panel`, `accent`, `focus.border`, `selection.bg`, `match.fg`, `role.user`, `role.assistant`, `role.tool`, `ok`, `warn`, `danger`, `info`, `diff.add`, `diff.del`.

| Theme | Notes |
|---|---|
| `auto` (default) | Detects a light or dark background (OSC 11 query with a 100 ms timeout); dark if unknown |
| `dark`, `light` | Truecolor with a 256-color fallback |
| `high-contrast` | WCAG AA-level contrast for all text tokens; bold focus |
| `mono` | No color at all. All state is conveyed by glyphs, bold, underline and reverse. Used automatically with `NO_COLOR` or `TERM=dumb`. |

Users can override any token in `[tui.theme.overrides]`. The syntax-highlighting theme follows the UI theme.

### 7.2 Glyphs

`tui.icons = "unicode"` (default) | `"nerd"` (Nerd Font icons for sources, kinds and tools) | `"ascii"` (borders `+-|`, badges `[missing]`, `[live]`). ASCII is chosen automatically when the locale is not UTF-8. Box drawing uses rounded corners in `unicode` mode. All widths are measured with `unicode-width` and graphemes with `unicode-segmentation`, so CJK, emoji and combining marks in paths and titles never break the layout.

### 7.3 Typography and layout rules

- Numbers are right-aligned in fixed-width columns. Sizes use binary units (`512 MB`) with 3 significant digits. Times are relative in lists (`2h ago`, `4mo`) and absolute in details (`2026-12-09 10:41`, local).
- Paths are shortened with `~` and middle-ellipsis, keeping the last two components. Titles are end-ellipsized.
- One accent color per screen. Selection and focus are distinct: the selection is a `◆` mark plus a tinted background, and the focus is a reverse-video row plus the `▌` gutter.
- There is no animation except the indexing and job progress indicators. Idle means **0% CPU**: no tick runs when nothing is changing.

---

## 8. Responsive behavior

| Width | Layout |
|---|---|
| ≥ 160 | Three panes (list · sub-list · details); viewer with outline |
| 100–159 | Two panes; details below the sub-list; outline toggle |
| 60–99 | Two panes, compact columns (size and time merged), footer shortened |
| 40–59 | Single pane; Tab cycles; the top bar collapses to icons |
| < 40 or < 12 rows | "Terminal too small" message (no render errors, no panics) |

Resizing re-lays out on the next frame. The scroll position stays anchored to the focused item.

---

## 9. Performance budget

| Metric | Target | How |
|---|---|---|
| First frame | ≤ 100 ms for any store size | Render the shell and the fast walk first; the index fills in later |
| Input to frame | p99 ≤ 16 ms at 100k sessions | Virtualized lists, a dirty-flag render, nothing heavy on the UI thread |
| Fuzzy filter | ≤ 30 ms to first results at 100k items | `nucleo` with incremental matching on worker threads |
| Full index of 1 GB | ≤ 1.5 s in the background; O(new bytes) on later runs | `claude::index` with the parallel probe and index cache (TRD §6) |
| Transcript open | ≤ 300 ms to the first screen for a 60 MB session | Line-offset index; decode and lay out only the visible window |
| Scrolling a transcript | p99 ≤ 16 ms | Cached laid-out records in an LRU keyed by (record, width, theme) |
| Memory | ≤ 250 MB RSS at 100k sessions | Compact rows (interned strings, ids not clones); transcripts not held in memory |
| Idle CPU | ~0% | Event-driven; the tick runs only while jobs or indexing are active |

These are enforced by render benches in CI (§11).

---

## 10. Architecture notes (summary of TRD §14)

- ratatui + crossterm with an Elm-style `App`/`Msg`/`update`/`view`. A worker pool and channels; no async runtime.
- **Generation counters** on every async request (filter, index, preview) so stale results are discarded.
- **Layout cache** per screen, invalidated on resize, theme change or data change.
- **Terminal handling:** alternate screen; mouse capture and bracketed paste on; keyboard enhancement (kitty protocol) when available, to tell apart `Ctrl-I` and `Tab`, `Esc` and `Alt`, and so on. `Ctrl-Z` suspends properly (restores the terminal, SIGTSTP, and re-inits on SIGCONT). A panic hook restores the terminal and prints the panic plus a bug-report hint.
- **Suspend and resume** for external commands (`o`, `E`) uses the same path as `Ctrl-Z`.

---

## 11. Testing and quality

| Layer | Approach |
|---|---|
| Snapshots | `insta` snapshots of every screen and modal at 60×20, 80×24, 120×40 and 200×60, in `dark` and `mono`. The mono snapshots must carry the same information (CI diffs the text). |
| Scenarios | Scripted key and mouse sequences against fixture roots, including async messages (an extended port of 1.x `SimulateUpdates`): browse → filter → select → delete → undo; archive → restore plan → toggle mode → confirm → job done; viewer search; resume command construction (with the process spawn stubbed). |
| Fuzz | `proptest` random event streams (keys, mouse, resize, async completions in random order). Invariants: no panic; every frame is exactly W×H; the cursor is always on a visible item; the selection is a subset of existing ids; no mutation without a confirm event. |
| Render benches | `criterion`: frame time per screen at 200×60 with 100k projects and sessions; filter latency; viewer first-screen time on a 60 MB fixture. Fails on a > 15% regression. |
| Terminal matrix (manual, per release) | macOS Terminal.app, iTerm2, Ghostty, kitty, WezTerm, Alacritty, VS Code terminal; GNOME Terminal and Konsole on Linux; tmux 3.x and an SSH session; `TERM=xterm-256color` and `TERM=linux` (16 colors). Checklist: colors, glyphs, mouse, OSC 52, OSC 8, resize, suspend. |
| Usability | Before 2.0.0: 5+ users, each given the 8 tasks in §12 with no docs; measure time to completion and errors. Any task over 60 s or with a wrong action leads to a design change. |

---

## 12. Acceptance scenarios

Each scenario must pass, scripted, on fixtures, and manually on the terminal matrix.

1. **Find and read.** From launch, find the session titled "…login test…" across 400 sessions and open it: ≤ 4 keystrokes after `/`, first screen ≤ 300 ms.
2. **Resume.** From that session, `o` opens `claude --resume <id>` in the right directory, and quitting Claude returns to the TUI at the same place.
3. **Retention rescue.** The Overview shows N at-risk sessions; `b` backs them up; the warning clears to "backed up · still at risk until cleanupPeriodDays is raised".
4. **Prune orphans.** Filter `!missing`, `a`, `d`: the plan modal lists the projects and bytes and names the backup-first archive; confirm; the job completes; `u` undoes; the projects reappear byte-identical.
5. **Selective restore.** Archives → open last night's archive → filter a project → select 2 sessions badged `+ new` → `r`: the plan shows "add 2 · …"; confirm; the sessions appear live, and `claude --resume` lists them.
6. **Migration remap.** Open an archive from another machine: a remap suggestion `/Users/alice → /Users/bob` is prefilled; the plan shows the encoded dirs after remap; the restore succeeds.
7. **Grok parity.** Switch to Grok (`` ` ``), sort by size, select 3 missing workspaces, delete with backup-first; the zips land in `~/ccb-backups/grok/` in a format ccb 1.1.2 can read.
8. **Safety under load.** While a backup job runs, keep browsing and filtering with p99 input latency ≤ 16 ms; cancel the job with `x`; no partial archive remains.
9. **Small and plain terminals.** At 60×20 in `mono` with `icons = ascii`, scenarios 1, 4 and 5 still complete.
10. **Live session.** A session that is live elsewhere shows `● live`; delete and restore-overwrite are disabled with a reason; the viewer follows new records in tail mode.

---

## 13. Non-TTY behavior

When stdin or stdout is not a TTY, `ccb browse` prints a TSV table and exits 0, with a hint on stderr (as in 1.x). It prints projects (Claude), workspaces (`--source grok`), or sessions (`--sessions`). `--json` prints the inventory document instead.

## 14. Out of scope for 2.0.0

Cross-session full-text search (2.1), diff between two sessions, inline images (sixel or kitty graphics), user plugins and scripting, multiple windows/splits of the same list, and Windows terminals.
