use ccb_core::archive::{self, frames::FrameEncoder, ArchiveWriter};
use ccb_core::snapshot::{snapshot_into, NoSink, SnapResult};
use std::io::Read;

#[test]
fn roundtrip_index_scan_and_standard_tar() {
    let src = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    // small files, a large file spanning frames, a partial JSONL tail, a long path
    let mut files: Vec<(String, Vec<u8>, bool)> = vec![];
    for i in 0..50 {
        files.push((format!("small/{i}.json"), format!("{{\"i\":{i}}}").into_bytes(), false));
    }
    let big: Vec<u8> = (0..20_000_000u32).map(|i| (i % 251) as u8).collect();
    files.push(("big.bin".into(), big.clone(), false));
    files.push(("t.jsonl".into(), b"{\"a\":1}\n{\"b\":2}\n{\"partial\"".to_vec(), true));
    let long = format!("deep/{}/x.jsonl", "d".repeat(150));
    files.push((long.clone(), b"{}\n".to_vec(), true));

    let mut w = ArchiveWriter::new(out.path(), "test", 3).unwrap();
    let mut enc = FrameEncoder::new(3, out.path()).unwrap();
    let mut snaps = vec![];
    for (rel, data, jsonl) in &files {
        let abs = src.path().join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, data).unwrap();
        match snapshot_into(&mut enc, &abs, &format!("claude/{rel}"), *jsonl, &mut NoSink).unwrap() {
            SnapResult::Ok(s) => snaps.push((rel.clone(), s)),
            other => panic!("{other:?}"),
        }
    }
    let (sink, locs) = enc.finish().unwrap();
    let locs = w.append(sink, locs).unwrap();
    let dest = out.path().join("a.tar.zst");
    let fin = w.finalize(br#"{"format":"ccb-archive"}"#, &dest, 0).unwrap();
    assert!(fin.size > 0);

    let (m, start) = archive::read_manifest(&dest).unwrap();
    assert_eq!(m, br#"{"format":"ccb-archive"}"#);

    // partial tail trimmed
    let t = snaps.iter().find(|(r, _)| r == "t.jsonl").unwrap();
    assert_eq!(t.1.len, 16);
    assert_eq!(t.1.tail_trimmed, 10);

    // indexed access for each entry
    for (rel, s) in &snaps {
        let (info, mut r) = archive::open_entry(&dest, start, &locs[s.entry]).unwrap();
        assert_eq!(info.path, format!("claude/{rel}"));
        let mut buf = vec![];
        r.read_to_end(&mut buf).unwrap();
        assert_eq!(blake3::hash(&buf).to_hex().to_string(), s.blake3);
    }

    // full frame-aware scan sees every entry at its indexed location
    let mut seen = 0;
    archive::scan_payload(&dest, start, |e| {
        let s = snaps.iter().find(|(r, _)| format!("claude/{r}") == e.info.path).unwrap();
        let l = locs[s.1.entry];
        assert_eq!((l.off, l.uoff), e.loc, "{}", e.info.path);
        seen += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, snaps.len());

    // standard tar + zstd reader sees manifest + all files
    let f = std::fs::File::open(&dest).unwrap();
    let mut ar = tar::Archive::new(zstd::stream::read::Decoder::new(f).unwrap());
    let names: Vec<String> = ar.entries().unwrap().map(|e| e.unwrap().path().unwrap().display().to_string()).collect();
    assert_eq!(names[0], "manifest.json");
    assert_eq!(names.len(), files.len() + 1);
    assert!(names.contains(&format!("claude/{long}")));
    assert!(std::fs::read_to_string(format!("{}.sha256", dest.display())).unwrap().starts_with(&fin.sha256));
}
