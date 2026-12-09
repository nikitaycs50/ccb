use ccb_core::events::{AutoPrompter, Cancel, Io, NullReporter};
use ccb_grok::{archive, backup, clean, restore, verify, workspaces, GrokInstall};
use std::path::Path;
use std::process::Command;

/// Path to a real ccb 1.x binary (e.g. downloaded v1.1.2). Tests that need
/// it are skipped when `CCB1_BIN` is unset.
fn ccb1() -> Option<std::path::PathBuf> {
    std::env::var_os("CCB1_BIN").map(std::path::PathBuf::from).filter(|p| p.exists())
}

fn make_db(p: &Path, global: bool, marker: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let c = rusqlite::Connection::open(p).unwrap();
    c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);").unwrap();
    c.execute("INSERT INTO ItemTable VALUES ('m', ?1)", [marker]).unwrap();
    if global {
        c.execute_batch("CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);").unwrap();
        c.execute("INSERT INTO cursorDiskKV VALUES ('composerData:1', ?1)", [marker]).unwrap();
    }
}

fn marker(p: &Path) -> String {
    let c = rusqlite::Connection::open(p).unwrap();
    c.query_row("SELECT value FROM ItemTable WHERE key='m'", [], |r| r.get(0)).unwrap()
}

#[test]
fn grok_backup_restore_and_1x_compat() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("CCB_STATE_DIR", tmp.path().join("state"));
    let user = tmp.path().join("Cursor/User");
    let proj = tmp.path().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    make_db(&user.join("globalStorage/state.vscdb"), true, "g1");
    make_db(&user.join("workspaceStorage/aaaa1111/state.vscdb"), false, "w1");
    std::fs::write(user.join("workspaceStorage/aaaa1111/workspace.json"), format!(r#"{{"folder":"file://{}"}}"#, proj.display())).unwrap();
    make_db(&user.join("workspaceStorage/bbbb2222/state.vscdb"), false, "gone");
    std::fs::write(user.join("workspaceStorage/bbbb2222/workspace.json"), r#"{"folder":"file:///no/such/dir"}"#).unwrap();

    let inst = GrokInstall::detect(Some(&user)).unwrap();
    assert_eq!(inst.app_name, "Cursor");
    let out = tmp.path().join("out");
    let pr = AutoPrompter { yes: true, force: false };
    let c = Cancel::default();
    let io = Io { reporter: &NullReporter, prompter: &pr, cancel: &c };

    let req = backup::GrokBackupRequest { out_dir: out.clone(), ..Default::default() };
    let plan = backup::plan(&inst, &req).unwrap();
    assert_eq!(plan.items.len(), 3);
    let o = backup::run(&inst, &plan, "full", &io).unwrap();
    let m = archive::read_manifest(&o.archive.path).unwrap();
    assert_eq!(m.workspaces.len(), 2);
    assert_eq!(m.source.as_deref(), Some("grok"));
    let names: Vec<String> = archive::members(&o.archive.path).unwrap().into_iter().map(|m| m.0).collect();
    assert_eq!(names.last().unwrap(), "manifest.json");
    assert!(verify::verify(&o.archive.path, true).unwrap().ok());

    // ccb 1.1.2 reads a 2.0 Grok zip (set CCB1_BIN to a 1.x binary)
    if let Some(ccb1) = ccb1() {
        let st = Command::new(&ccb1).args(["verify", o.archive.path.to_str().unwrap()]).output().unwrap();
        assert!(st.status.success(), "1.x verify: {}", String::from_utf8_lossy(&st.stderr));
        let st = Command::new(&ccb1).args(["list", o.archive.path.to_str().unwrap()]).output().unwrap();
        assert!(st.status.success());
        assert!(String::from_utf8_lossy(&st.stdout).contains("aaaa1111"));

        // 2.0 reads a 1.x zip
        let out1 = tmp.path().join("out1");
        let st =
            Command::new(&ccb1).args(["backup", "-y", "--no-reveal", "--user-dir", user.to_str().unwrap(), "-o", out1.to_str().unwrap()]).output().unwrap();
        assert!(st.status.success(), "1.x backup: {}", String::from_utf8_lossy(&st.stderr));
        let z1 = archive::resolve(&out1).unwrap();
        let m1 = archive::read_manifest(&z1).unwrap();
        assert!(m1.is_v1x());
        assert!(verify::verify(&z1, true).unwrap().ok());
    }

    // change live data, leave a stale WAL, then restore one workspace
    let wdb = user.join("workspaceStorage/aaaa1111/state.vscdb");
    {
        let c = rusqlite::Connection::open(&wdb).unwrap();
        c.execute("UPDATE ItemTable SET value='changed' WHERE key='m'", []).unwrap();
    }
    std::fs::write(format!("{}-wal", wdb.display()), b"stale wal bytes").unwrap();
    let rreq = restore::GrokRestoreRequest { workspace: Some("aaaa1111".into()), safety_dir: out.clone(), no_auto_close: true, ..Default::default() };
    let rp = restore::plan(&inst, &o.archive.path, &rreq).unwrap();
    assert_eq!(rp.targets.len(), 1);
    let ro = restore::apply(&inst, &rp, &rreq, &io).unwrap();
    assert_eq!(ro.written, 1);
    assert!(!Path::new(&format!("{}-wal", wdb.display())).exists(), "stale WAL must be removed (L19)");
    assert_eq!(marker(&wdb), "w1");
    // safety zip covers only the touched workspace
    let sm = archive::read_manifest(ro.safety.as_ref().unwrap()).unwrap();
    assert!(sm.global.is_none());
    assert_eq!(sm.workspaces.len(), 1);

    // prune: missing AND older-than 0 → only the missing one
    let all = workspaces::scan(&user).unwrap();
    let cands = clean::prune_candidates(&all, &clean::PruneCriteria { missing_only: true, ..Default::default() }).unwrap();
    assert_eq!(cands.len(), 1);
    let r = clean::remove(&inst, &cands, true, false, &out, &io).unwrap();
    assert_eq!(r.removed, 1);
    assert!(!user.join("workspaceStorage/bbbb2222").exists());
    assert!(user.join("workspaceStorage/aaaa1111").exists());
}
