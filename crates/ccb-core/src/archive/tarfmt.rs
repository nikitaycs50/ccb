//! Minimal, deterministic ustar/PAX encoder and a tolerant parser.
//! We write tar ourselves so frame boundaries are fully under our control.

use crate::{Error, Result};
use std::io::Read;

pub const BLOCK: usize = 512;
const USTAR_MAX_SIZE: u64 = 0o77777777777;

pub fn pad_len(n: u64) -> usize {
    ((BLOCK as u64 - n % BLOCK as u64) % BLOCK as u64) as usize
}

fn octal(field: &mut [u8], v: u64) {
    let w = field.len() - 1;
    let s = format!("{v:0w$o}");
    let s = if s.len() > w { "0".repeat(w) } else { s };
    field[..w].copy_from_slice(s.as_bytes());
    field[w] = 0;
}

fn pax_record(key: &str, val: &str) -> Vec<u8> {
    let body = format!(" {key}={val}\n");
    let mut len = body.len() + 1;
    loop {
        let total = len.to_string().len() + body.len();
        if total == len {
            break;
        }
        len = total;
    }
    format!("{len}{body}").into_bytes()
}

fn raw_header(name: &[u8], size: u64, mode: u32, mtime: u64, typeflag: u8) -> [u8; BLOCK] {
    let mut h = [0u8; BLOCK];
    let n = name.len().min(100);
    h[..n].copy_from_slice(&name[..n]);
    octal(&mut h[100..108], mode as u64);
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], if size > USTAR_MAX_SIZE { 0 } else { size });
    octal(&mut h[136..148], mtime.min(USTAR_MAX_SIZE));
    h[156] = typeflag;
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    for b in &mut h[148..156] {
        *b = b' ';
    }
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    h
}

/// Header block(s) for one regular file (PAX extended header when needed).
pub fn file_header(path: &str, size: u64, mode: u32, mtime: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(BLOCK * 3);
    let needs_pax = path.len() > 100 || size > USTAR_MAX_SIZE || !path.is_ascii();
    if needs_pax {
        let mut recs = pax_record("path", path);
        if size > USTAR_MAX_SIZE {
            recs.extend(pax_record("size", &size.to_string()));
        }
        out.extend_from_slice(&raw_header(b"././@PaxHeader", recs.len() as u64, 0o644, mtime, b'x'));
        let rl = recs.len() as u64;
        out.extend(recs);
        out.extend(std::iter::repeat_n(0u8, pad_len(rl)));
    }
    out.extend_from_slice(&raw_header(path.as_bytes(), size, mode & 0o7777, mtime, b'0'));
    out
}

/// Two zero blocks.
pub fn eof_marker() -> Vec<u8> {
    vec![0u8; BLOCK * 2]
}

#[derive(Debug, Clone)]
pub struct EntryInfo {
    pub path: String,
    pub size: u64,
    pub mode: u32,
    pub mtime: u64,
    pub typeflag: u8,
}

fn parse_num(field: &[u8]) -> u64 {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        // base-256
        let mut v: u64 = 0;
        for (i, b) in field.iter().enumerate() {
            let b = if i == 0 { b & 0x7f } else { *b };
            v = (v << 8) | b as u64;
        }
        return v;
    }
    let s: String = field.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
    u64::from_str_radix(s.trim(), 8).unwrap_or(0)
}

fn cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).to_string()
}

fn bad(detail: &str) -> Error {
    Error::Format { archive: "tar stream".into(), detail: detail.into() }
}

/// Read exactly `buf.len()` bytes; Ok(false) on clean EOF at offset 0.
fn read_block(r: &mut dyn Read, buf: &mut [u8]) -> Result<bool> {
    let mut got = 0;
    while got < buf.len() {
        let n = r.read(&mut buf[got..]).map_err(|e| bad(&format!("read: {e}")))?;
        if n == 0 {
            if got == 0 {
                return Ok(false);
            }
            return Err(bad("truncated tar header"));
        }
        got += n;
    }
    Ok(true)
}

/// Parse the next entry header (consuming PAX headers). `None` = end marker / EOF.
pub fn read_header(r: &mut dyn Read) -> Result<Option<EntryInfo>> {
    let mut pax_path: Option<String> = None;
    let mut pax_size: Option<u64> = None;
    loop {
        let mut h = [0u8; BLOCK];
        if !read_block(r, &mut h)? {
            return Ok(None);
        }
        if h.iter().all(|&b| b == 0) {
            return Ok(None);
        }
        let stored = parse_num(&h[148..156]);
        let mut sum: u64 = 0;
        for (i, b) in h.iter().enumerate() {
            sum += if (148..156).contains(&i) { b' ' as u64 } else { *b as u64 };
        }
        if stored != sum {
            return Err(bad("tar header checksum mismatch"));
        }
        let typeflag = h[156];
        let size = parse_num(&h[124..136]);
        if typeflag == b'x' || typeflag == b'g' {
            let mut data = vec![0u8; size as usize];
            r.read_exact(&mut data).map_err(|_| bad("truncated pax header"))?;
            let mut pad = vec![0u8; pad_len(size)];
            r.read_exact(&mut pad).map_err(|_| bad("truncated pax padding"))?;
            if typeflag == b'x' {
                let mut rest = &data[..];
                while !rest.is_empty() {
                    let sp = rest.iter().position(|&b| b == b' ').ok_or_else(|| bad("pax record"))?;
                    let len: usize = std::str::from_utf8(&rest[..sp]).ok().and_then(|s| s.parse().ok()).ok_or_else(|| bad("pax len"))?;
                    if len == 0 || len > rest.len() {
                        return Err(bad("pax record length"));
                    }
                    let rec = &rest[sp + 1..len - 1];
                    if let Some(eq) = rec.iter().position(|&b| b == b'=') {
                        let k = String::from_utf8_lossy(&rec[..eq]);
                        let v = String::from_utf8_lossy(&rec[eq + 1..]).to_string();
                        match &*k {
                            "path" => pax_path = Some(v),
                            "size" => pax_size = v.parse().ok(),
                            _ => {}
                        }
                    }
                    rest = &rest[len..];
                }
            }
            continue;
        }
        let mut path = cstr(&h[0..100]);
        if &h[257..262] == b"ustar" {
            let prefix = cstr(&h[345..500]);
            if !prefix.is_empty() {
                path = format!("{prefix}/{path}");
            }
        }
        return Ok(Some(EntryInfo {
            path: pax_path.unwrap_or(path),
            size: pax_size.unwrap_or(size),
            mode: parse_num(&h[100..108]) as u32,
            mtime: parse_num(&h[136..148]),
            typeflag,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_short_and_long() {
        for p in ["a.txt".to_string(), "claude/".to_string() + &"x".repeat(180) + "/é.jsonl"] {
            let h = file_header(&p, 12345, 0o644, 1_700_000_000);
            let mut r = &h[..];
            let e = read_header(&mut r).unwrap().unwrap();
            assert_eq!(e.path, p);
            assert_eq!(e.size, 12345);
            assert_eq!(e.mode, 0o644);
        }
    }
}
