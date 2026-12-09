//! One project matcher for every command (TRD §5.4).

use crate::layout::encode_path;
use crate::scan::Project;
use ccb_core::{Error, Result};

/// Resolve a selector to project indices. Exact forms first; a bare name
/// matches the last path component or a component-boundary suffix;
/// `substring:` matches anywhere. Ambiguity is an error.
pub fn select(projects: &[Project], sel: &str) -> Result<Vec<usize>> {
    let items: Vec<(String, Option<String>)> = projects.iter().map(|p| (p.encoded.clone(), p.path.clone())).collect();
    select_by(&items, sel)
}

/// Same matcher over `(encoded, path)` pairs (used for archive manifests).
pub fn select_by(projects: &[(String, Option<String>)], sel: &str) -> Result<Vec<usize>> {
    struct P<'a> {
        encoded: &'a str,
        path: Option<&'a str>,
    }
    impl P<'_> {
        fn label(&self) -> String {
            self.path.unwrap_or(self.encoded).to_string()
        }
    }
    let projects: Vec<P> = projects.iter().map(|(e, p)| P { encoded: e, path: p.as_deref() }).collect();
    let sel = sel.trim();
    if let Some(sub) = sel.strip_prefix("substring:") {
        let hits: Vec<usize> = projects.iter().enumerate().filter(|(_, p)| p.label().contains(sub) || p.encoded.contains(sub)).map(|(i, _)| i).collect();
        if hits.is_empty() {
            return Err(Error::NotFound(format!("no project contains {sub:?}")));
        }
        return Ok(hits);
    }
    let expanded = ccb_core::fsx::expand_tilde(sel).display().to_string();
    let abs = if expanded.starts_with('/') { Some(expanded.trim_end_matches('/').to_string()) } else { None };
    // exact: encoded dir, absolute path, encode(abs)
    let exact: Vec<usize> = projects
        .iter()
        .enumerate()
        .filter(|(_, p)| p.encoded == sel || abs.as_ref().is_some_and(|a| p.path == Some(a.as_str()) || encode_path(a) == p.encoded))
        .map(|(i, _)| i)
        .collect();
    if !exact.is_empty() {
        return Ok(exact);
    }
    if abs.is_some() {
        return Err(Error::NotFound(format!("no Claude Code project for {sel}")));
    }
    let needle = sel.trim_matches('/');
    let hits: Vec<usize> = projects
        .iter()
        .enumerate()
        .filter(|(_, p)| match p.path {
            Some(path) => path == needle || path.ends_with(&format!("/{needle}")),
            None => p.encoded.ends_with(&format!("-{}", encode_path(needle))),
        })
        .map(|(i, _)| i)
        .collect();
    match hits.len() {
        0 => Err(Error::NotFound(format!("no project matches {sel:?} (try `ccb list` or substring:{sel})"))),
        1 => Ok(hits),
        _ => Err(Error::Ambiguous { query: sel.into(), matches: hits.iter().map(|&i| projects[i].label()).collect() }),
    }
}

/// Union of several selectors (deduplicated, in inventory order).
pub fn select_many(projects: &[Project], sels: &[String]) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    for s in sels {
        for i in select(projects, s)? {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out.sort();
    Ok(out)
}
