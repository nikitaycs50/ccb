use ccb_claude::backup::{self, BackupRequest};
use ccb_claude::restore::{self, Action, Mode, RestoreRequest};
use ccb_claude::{prune, scan, verify, ClaudeRoot};
use ccb_core::events::{AutoPrompter, Cancel, Io, NullReporter};
use std::fs;
use std::path::Path;

fn io<'a>(p: &'a AutoPrompter, c: &'a Cancel) -> Io<'a> {
    Io { reporter: &NullReporter, prompter: p, cancel: c }
}

fn line(ty: &str, cwd: &str, ts: &str, text: &str) -> String {
    format!(r#"{{"type":"{ty}","timestamp":"{ts}","cwd":"{cwd}","sessionId":"s","message":{{"role":"{ty}","content":"{text}"}}}}"#) + "\n"
}

fn fixture(root: &Path, work: &Path) {
    let proj = work.join("app");
    fs::create_dir_all(&proj).unwrap();
    let enc = ccb_claude::layout::encode_path(&proj.display().to_string());
    let pd = root.join("projects").join(&enc);
    fs::create_dir_all(pd.join("s1/subagents")).unwrap();
    fs::create_dir_all(pd.join("memory")).unwrap();
    let cwd = proj.display().to_string();
    let mut t = line("user", &cwd, "2026-12-01T10:00:00Z", "Fix login");
    t += &line("assistant", &cwd, "2026-12-01T10:00:01Z", "ok");
    t += "{\"type\":\"ai-title\",\"aiTitle\":\"Fix login bug\"}\n";
    fs::write(pd.join("s1.jsonl"), &t).unwrap();
    // a large transcript to exercise multi-frame entries
    let mut big = String::new();
    for i in 0..60_000 {
        big += &line("user", &cwd, "2026-12-02T10:00:00Z", &format!("message number {i} with some padding text"));
    }
    fs::write(pd.join("s2.jsonl"), &big).unwrap();
    fs::write(pd.join("s1/subagents/agent-a.jsonl"), line("assistant", &cwd, "2026-12-01T10:00:02Z", "sub")).unwrap();
    fs::write(pd.join("memory/MEMORY.md"), "- fact\n").unwrap();
    // a project whose folder is gone
    let gone = root.join("projects").join("-gone-project");
    fs::create_dir_all(&gone).unwrap();
    fs::write(gone.join("s3.jsonl"), line("user", "/gone/project", "2026-01-01T00:00:00Z", "old")).unwrap();
    fs::create_dir_all(root.join("file-history/s1")).unwrap();
    fs::write(root.join("file-history/s1/abc@v1"), "v1").unwrap();
    fs::write(root.join("history.jsonl"), "{\"display\":\"a\",\"timestamp\":1}\n").unwrap();
    fs::write(root.join(".credentials.json"), "secret").unwrap();
    fs::create_dir_all(root.join("sessions")).unwrap();
    fs::write(root.join("settings.json"), "{}").unwrap();
    fs::create_dir_all(root.join("brand-new-dir")).unwrap();
    fs::write(root.join("brand-new-dir/x"), "x").unwrap();
}

#[test]
fn backup_verify_restore_prune() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("CCB_STATE_DIR", tmp.path().join("state"));
    std::env::set_var("CCB_FIXED_STAMP", "20261209-120000");
    let root_dir = tmp.path().join("claude");
    let work = tmp.path().join("work");
    fixture(&root_dir, &work);
    let root = ClaudeRoot::at(&root_dir);
    let out = tmp.path().join("backups");
    let pr = AutoPrompter { yes: true, force: false };
    let c = Cancel::default();

    let mut inv = scan::scan(&root).unwrap();
    assert_eq!(inv.projects.len(), 2);
    assert_eq!(inv.unknown_top_level, vec!["brand-new-dir/".to_string()]);
    let app = inv.projects.iter().find(|p| p.path.is_some() && !p.is_missing()).unwrap().clone();
    assert_eq!(app.sessions.len(), 2);
    inv.index_all();

    let req = BackupRequest { out_dir: out.clone(), level: 3, mem: 64 << 20, verify: true, ..Default::default() };
    let o = backup::run(&inv, &req, &io(&pr, &c), &|_| {}).unwrap().unwrap();
    assert_eq!(o.kind, "full");
    assert!(o.archive.file_name().unwrap().to_string_lossy().starts_with("ccb-claude-"));
    let names: Vec<String> = ccb_claude::manifest::Opened::open(&o.archive).unwrap().manifest.files.iter().map(|f| f.path.clone()).collect();
    assert!(names.iter().any(|n| n.ends_with("/s1.jsonl")));
    assert!(names.iter().any(|n| n == "claude/file-history/s1/abc@v1"));
    assert!(!names.iter().any(|n| n.contains("credentials") || n.contains("settings.json") || n.contains("brand-new")));
    let m = ccb_claude::manifest::Opened::open(&o.archive).unwrap().manifest;
    let s1 = m.projects.iter().flat_map(|p| &p.sessions).find(|s| s.id == "s1").unwrap();
    assert_eq!(s1.title.as_deref(), Some("Fix login bug"));
    assert_eq!(s1.subagents, 1);

    let rep = verify::verify(&o.archive, false, &io(&pr, &c)).unwrap();
    assert!(rep.ok(), "{}", rep.summary());

    // restore into an empty root: everything is Add
    let empty = tmp.path().join("restored");
    let rreq = RestoreRequest { to: Some(empty.clone()), safety_dir: out.clone(), level: 3, ..Default::default() };
    let plan = restore::plan(&o.archive, &rreq, &root).unwrap();
    assert!(plan.rows.iter().all(|r| r.action == Action::Add));
    let res = restore::apply(plan, &rreq, &io(&pr, &c)).unwrap();
    assert_eq!(res.written, names.len());
    let enc = app.encoded.clone();
    assert_eq!(fs::read(empty.join("projects").join(&enc).join("s2.jsonl")).unwrap(), fs::read(root_dir.join("projects").join(&enc).join("s2.jsonl")).unwrap());
    // restoring again is a no-op
    let plan = restore::plan(&o.archive, &rreq, &root).unwrap();
    assert!(plan.rows.iter().all(|r| r.action == Action::Identical), "{:?}", plan.counts);

    // live grew → keep-live; live truncated to a prefix → extend; diverged → conflict
    let s1 = empty.join("projects").join(&enc).join("s1.jsonl");
    let orig = fs::read(&s1).unwrap();
    let mut grown = orig.clone();
    grown.extend_from_slice(b"{\"type\":\"user\"}\n");
    fs::write(&s1, &grown).unwrap();
    let mem = empty.join("projects").join(&enc).join("memory/MEMORY.md");
    fs::write(&mem, "- changed\n").unwrap();
    let s2 = empty.join("projects").join(&enc).join("s2.jsonl");
    let full = fs::read(&s2).unwrap();
    // cut s2 at a line boundary
    let cut = full[..full.len() / 2].iter().rposition(|&b| b == b'\n').unwrap() + 1;
    fs::write(&s2, &full[..cut]).unwrap();
    let plan = restore::plan(&o.archive, &rreq, &root).unwrap();
    let act = |suffix: &str| plan.rows.iter().find(|r| r.target_rel.ends_with(suffix)).unwrap().action;
    assert_eq!(act("/s1.jsonl"), Action::KeepLive);
    assert_eq!(act("/s2.jsonl"), Action::Extend);
    assert_eq!(act("memory/MEMORY.md"), Action::Conflict);
    let res = restore::apply(plan, &rreq, &io(&pr, &c)).unwrap();
    assert_eq!(res.written, 1);
    assert!(res.safety_archive.is_some());
    assert_eq!(fs::read(&s2).unwrap(), full);
    assert_eq!(fs::read(&s1).unwrap(), grown);
    assert!(verify::verify(res.safety_archive.as_ref().unwrap(), false, &io(&pr, &c)).unwrap().ok());

    // overwrite mode resolves the conflict
    let ow = RestoreRequest { mode: Mode::Overwrite, ..rreq.clone() };
    let plan = restore::plan(&o.archive, &ow, &root).unwrap();
    restore::apply(plan, &ow, &io(&pr, &c)).unwrap();
    assert_eq!(fs::read_to_string(&mem).unwrap(), "- fact\n");
    assert!(ccb_core::journal::open_journals().is_empty());

    // remap + rewrite-cwd moves the project
    let moved = tmp.path().join("moved");
    let old_home = work.display().to_string();
    let rm = RestoreRequest { to: Some(moved.clone()), remap: vec![(old_home.clone(), "/elsewhere".into())], rewrite_cwd: true, ..rreq.clone() };
    let plan = restore::plan(&o.archive, &rm, &root).unwrap();
    restore::apply(plan, &rm, &io(&pr, &c)).unwrap();
    let t = fs::read_to_string(moved.join("projects/-elsewhere-app/s1.jsonl")).unwrap();
    assert!(t.contains("\"cwd\":\"/elsewhere/app\""));

    // prune the missing project (backup first)
    let preq = prune::PruneRequest { missing_only: true, backup_first: true, out_dir: out.clone(), level: 3, ..Default::default() };
    let plan = prune::plan(&inv, &preq).unwrap();
    assert_eq!(plan.candidates.len(), 1);
    let po = prune::apply(&inv, &plan, &preq, &io(&pr, &c)).unwrap();
    assert!(po.backup.is_some());
    assert!(!root_dir.join("projects/-gone-project").exists());
    assert!(root_dir.join("projects").join(&enc).exists());

    // --since last: nothing changed → only newer files
    let inc = BackupRequest { since: Some("last".into()), ..req.clone() };
    let inv2 = scan::scan(&root).unwrap();
    let p = backup::plan(&inv2, &inc).unwrap();
    assert_eq!(p.kind, "partial");

    // corrupt one byte → verify fails
    let mut bytes = fs::read(&o.archive).unwrap();
    let n = bytes.len();
    bytes[n / 2] ^= 0xff;
    fs::write(&o.archive, &bytes).unwrap();
    let rep = verify::verify(&o.archive, false, &io(&pr, &c)).unwrap();
    assert!(!rep.ok());
}
