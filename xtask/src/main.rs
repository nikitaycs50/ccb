//! Developer and release tasks: `cargo xtask <task>`.
//!
//! - `dist-assets [--out DIR]`: shell completions + man pages from the clap tree
//! - `brew-formula --version X.Y.Z --sums SHA256SUMS [--template T] [--out F]`
//! - `gen-fixture --out DIR [--projects N] [--sessions N] [--seed S]`: synthetic ~/.claude

use clap::{Parser, Subcommand};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "xtask")]
struct Args {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Generate completions (bash, zsh, fish) and man pages.
    DistAssets {
        #[arg(long, default_value = "target/dist-assets")]
        out: PathBuf,
    },
    /// Render packaging/homebrew/ccb.rb.tmpl with a version and SHA256SUMS.
    BrewFormula {
        #[arg(long)]
        version: String,
        #[arg(long)]
        sums: PathBuf,
        #[arg(long, default_value = "packaging/homebrew/ccb.rb.tmpl")]
        template: PathBuf,
        /// Output file (default: stdout).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Render the prerelease formula (`ccb-beta`, conflicts with `ccb`).
        #[arg(long)]
        beta: bool,
    },
    /// Build a deterministic synthetic Claude Code root for tests and benches.
    GenFixture {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 12)]
        projects: usize,
        #[arg(long, default_value_t = 200)]
        sessions: usize,
        /// Approximate lines per transcript.
        #[arg(long, default_value_t = 60)]
        lines: usize,
        #[arg(long, default_value_t = 42)]
        seed: u64,
    },
}

fn main() {
    let a = Args::parse();
    let r = match a.task {
        Task::DistAssets { out } => dist_assets(&out),
        Task::BrewFormula { version, sums, template, out, beta } => brew_formula(&version, &sums, &template, out.as_deref(), beta),
        Task::GenFixture { out, projects, sessions, lines, seed } => gen_fixture(&out, projects, sessions, lines, seed),
    };
    if let Err(e) = r {
        eprintln!("xtask: {e}");
        std::process::exit(1);
    }
}

type R = Result<(), String>;

fn dist_assets(out: &Path) -> R {
    use clap_complete::{generate_to, Shell};
    let comp = out.join("completions");
    let man = out.join("man");
    fs::create_dir_all(&comp).map_err(|e| e.to_string())?;
    fs::create_dir_all(&man).map_err(|e| e.to_string())?;
    for sh in [Shell::Bash, Shell::Zsh, Shell::Fish] {
        let mut cmd = ccb_cli::command();
        generate_to(sh, &mut cmd, "ccb", &comp).map_err(|e| e.to_string())?;
    }
    // ccb.bash is what bash-completion expects in the tarball
    let b = comp.join("ccb.bash");
    if !b.exists() {
        return Err("bash completion missing".into());
    }
    let cmd = ccb_cli::command();
    write_man(&cmd, &man, "ccb")?;
    for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set()) {
        let name = format!("ccb-{}", sub.get_name());
        write_man(sub, &man, &name)?;
        for sub2 in sub.get_subcommands().filter(|s| !s.is_hide_set()) {
            write_man(sub2, &man, &format!("{name}-{}", sub2.get_name()))?;
        }
    }
    println!("wrote {}", out.display());
    Ok(())
}

fn write_man(cmd: &clap::Command, dir: &Path, name: &str) -> R {
    // clap needs a 'static name; xtask is short-lived
    let c = cmd.clone().name(&*Box::leak(name.to_string().into_boxed_str()));
    let mut buf = Vec::new();
    clap_mangen::Man::new(c).render(&mut buf).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{name}.1")), buf).map_err(|e| e.to_string())
}

const TARGETS: &[&str] = &["aarch64-apple-darwin", "x86_64-apple-darwin", "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"];

fn brew_formula(version: &str, sums: &Path, template: &Path, out: Option<&Path>, beta: bool) -> R {
    let version = version.trim_start_matches('v');
    let sums = fs::read_to_string(sums).map_err(|e| format!("{}: {e}", sums.display()))?;
    let mut by_file: HashMap<String, String> = HashMap::new();
    for l in sums.lines() {
        let mut it = l.split_whitespace();
        if let (Some(h), Some(f)) = (it.next(), it.next()) {
            by_file.insert(f.trim_start_matches('*').to_string(), h.to_string());
        }
    }
    let mut s = fs::read_to_string(template).map_err(|e| format!("{}: {e}", template.display()))?;
    s = s.replace("{{version}}", version);
    let (class, formula, extra) =
        if beta { ("CcbBeta", "ccb-beta", "\n  conflicts_with \"ccb\", because: \"both install a `ccb` binary\"\n") } else { ("Ccb", "ccb", "") };
    s = s.replace("{{class}}", class).replace("{{formula}}", formula).replace("{{extra}}", extra);
    for t in TARGETS {
        let file = format!("ccb-{version}-{t}.tar.xz");
        let h = by_file.get(&file).ok_or_else(|| format!("{file} missing from SHA256SUMS"))?;
        if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("bad sha256 for {file}"));
        }
        s = s.replace(&format!("{{{{sha_{}}}}}", t.replace('-', "_")), h);
    }
    if s.contains("{{") {
        return Err("unrendered placeholder left in template".into());
    }
    match out {
        Some(p) => fs::write(p, s).map_err(|e| e.to_string()),
        None => std::io::stdout().write_all(s.as_bytes()).map_err(|e| e.to_string()),
    }
}

/// xorshift64* — deterministic, dependency-free.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn uuid(&mut self) -> String {
        let a = self.next();
        let b = self.next();
        format!("{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xfff, (b >> 52) & 0xfff, b & 0xffff_ffff_ffff)
    }
}

const WORDS: &[&str] = &[
    "fix",
    "flaky",
    "login",
    "test",
    "refactor",
    "auth",
    "middleware",
    "migrate",
    "postgres",
    "cache",
    "memory",
    "leak",
    "add",
    "retry",
    "parser",
    "build",
    "docs",
    "deploy",
    "api",
    "schema",
];

fn gen_fixture(out: &Path, projects: usize, sessions: usize, lines: usize, seed: u64) -> R {
    let mut rng = Rng(seed.max(1));
    let err = |e: std::io::Error| e.to_string();
    let root = out;
    fs::create_dir_all(root.join("projects")).map_err(err)?;
    fs::write(root.join("settings.json"), "{\n  \"cleanupPeriodDays\": 30\n}\n").map_err(err)?;
    let now = 1_765_000_000u64; // fixed epoch for determinism
    let mut history = String::new();
    for p in 0..projects {
        let path = if p % 5 == 4 { format!("/nonexistent/fixture/old-{p}") } else { format!("/tmp/ccb-fixture/proj-{p}") };
        let enc: String = path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let pdir = root.join("projects").join(&enc);
        fs::create_dir_all(pdir.join("memory")).map_err(err)?;
        fs::write(pdir.join("memory/MEMORY.md"), format!("# Project {p}\n- uses fixtures\n")).map_err(err)?;
        let n = sessions / projects + usize::from(p < sessions % projects);
        for _ in 0..n {
            let sid = rng.uuid();
            let start = now - rng.below(60 * 86400);
            let mut f = String::new();
            let title: Vec<&str> = (0..4).map(|_| WORDS[rng.below(WORDS.len() as u64) as usize]).collect();
            let title = title.join(" ");
            let mut parent: Option<String> = None;
            let k = lines / 2 + rng.below(lines as u64) as usize;
            for i in 0..k {
                let uuid = rng.uuid();
                let ts = chrono_like(start + i as u64 * 7);
                let pj = parent.as_ref().map(|p| format!("\"{p}\"")).unwrap_or_else(|| "null".into());
                let line = if i % 2 == 0 {
                    let text = if i == 0 { title.clone() } else { format!("{} please", WORDS[rng.below(20) as usize]) };
                    serde_json::json!({"type":"user","uuid":uuid,"parentUuid":serde_json::from_str::<serde_json::Value>(&pj).unwrap(),"sessionId":sid,"cwd":path,"timestamp":ts,"version":"2.0.0","gitBranch":"main","message":{"role":"user","content":text}})
                } else {
                    serde_json::json!({"type":"assistant","uuid":uuid,"parentUuid":serde_json::from_str::<serde_json::Value>(&pj).unwrap(),"sessionId":sid,"cwd":path,"timestamp":ts,"message":{"role":"assistant","model":"claude-opus-5-5","content":[{"type":"text","text":format!("Working on **{}**. Here is `code` and a list:\n- one\n- two", WORDS[rng.below(20) as usize])},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}]}})
                };
                f.push_str(&line.to_string());
                f.push('\n');
                parent = Some(uuid);
            }
            fs::write(pdir.join(format!("{sid}.jsonl")), f).map_err(err)?;
            history.push_str(&serde_json::json!({"display": title, "timestamp": start * 1000, "project": path}).to_string());
            history.push('\n');
        }
    }
    fs::write(root.join("history.jsonl"), history).map_err(err)?;
    println!("wrote fixture to {} ({projects} projects, {sessions} sessions)", root.display());
    Ok(())
}

/// Seconds since epoch → RFC 3339 UTC (no chrono needed in xtask).
fn chrono_like(secs: u64) -> String {
    let days = secs / 86400;
    let rem = secs % 86400;
    let (y, m, d) = civil(days as i64);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", rem / 3600, (rem / 60) % 60, rem % 60)
}

fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
