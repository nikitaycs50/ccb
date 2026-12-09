//! Virtualized list state: stable-id cursor, selection, filter, sort.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Size,
    Time,
    Name,
    Created,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Size => "size",
            SortKey::Time => "last",
            SortKey::Name => "name",
            SortKey::Created => "created",
        }
    }
}

/// One row's sortable/filterable data.
pub struct RowKey<'a> {
    pub id: &'a str,
    pub text: String,
    pub size: u64,
    pub time: i64,
    pub created: i64,
    pub flags: &'a [&'a str],
}

#[derive(Default, Clone)]
pub struct Lst {
    /// Visible order: indices into the source vector.
    pub ids: Vec<usize>,
    pub keys: Vec<String>,
    pub cursor: usize,
    pub offset: usize,
    pub selected: HashSet<String>,
    pub filter: String,
    pub sort: Option<(SortKey, bool)>,
    pub height: usize,
    pub hidden_selected: usize,
}

impl Lst {
    pub fn new(sort: SortKey, desc: bool) -> Self {
        Lst { sort: Some((sort, desc)), ..Default::default() }
    }

    pub fn current(&self) -> Option<usize> {
        self.ids.get(self.cursor).copied()
    }
    pub fn current_key(&self) -> Option<&str> {
        self.keys.get(self.cursor).map(String::as_str)
    }
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Rebuild visible order from rows, keeping the cursor on the same id.
    pub fn rebuild(&mut self, rows: Vec<RowKey>) {
        let keep = self.current_key().map(str::to_string);
        let mut f = self.filter.trim().to_string();
        let mut flags: Vec<String> = vec![];
        let mut words = vec![];
        for w in f.split_whitespace() {
            if let Some(fl) = w.strip_prefix('!') {
                flags.push(fl.to_ascii_lowercase());
            } else {
                words.push(w.to_string());
            }
        }
        f = words.join(" ");
        let mut scored: Vec<(usize, u32, &RowKey)> = Vec::with_capacity(rows.len());
        let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
        let pat = (!f.is_empty()).then(|| Pattern::parse(&f, CaseMatching::Ignore, Normalization::Smart));
        let mut buf = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if !flags.iter().all(|fl| r.flags.iter().any(|x| x.starts_with(fl.as_str()))) {
                continue;
            }
            let score = match &pat {
                Some(p) => match p.score(Utf32Str::new(&r.text, &mut buf), &mut matcher) {
                    Some(s) => s,
                    None => continue,
                },
                None => 0,
            };
            scored.push((i, score, r));
        }
        if pat.is_some() {
            scored.sort_by_key(|a| std::cmp::Reverse(a.1));
        } else if let Some((k, desc)) = self.sort {
            scored.sort_by(|a, b| {
                let o = match k {
                    SortKey::Size => a.2.size.cmp(&b.2.size),
                    SortKey::Time => a.2.time.cmp(&b.2.time),
                    SortKey::Created => a.2.created.cmp(&b.2.created),
                    SortKey::Name => a.2.text.to_lowercase().cmp(&b.2.text.to_lowercase()),
                };
                if desc {
                    o.reverse()
                } else {
                    o
                }
            });
        }
        self.ids = scored.iter().map(|s| s.0).collect();
        self.keys = scored.iter().map(|s| s.2.id.to_string()).collect();
        let visible: HashSet<&str> = self.keys.iter().map(String::as_str).collect();
        self.hidden_selected = self.selected.iter().filter(|k| !visible.contains(k.as_str())).count();
        let all: HashSet<&str> = rows.iter().map(|r| r.id).collect();
        self.selected.retain(|k| all.contains(k.as_str()));
        self.cursor = keep.and_then(|k| self.keys.iter().position(|x| *x == k)).unwrap_or(0).min(self.ids.len().saturating_sub(1));
        self.clamp();
    }

    pub fn clamp(&mut self) {
        if self.ids.is_empty() {
            self.cursor = 0;
            self.offset = 0;
            return;
        }
        self.cursor = self.cursor.min(self.ids.len() - 1);
        let h = self.height.max(1);
        if self.cursor < self.offset {
            self.offset = self.cursor;
        } else if self.cursor >= self.offset + h {
            self.offset = self.cursor + 1 - h;
        }
        self.offset = self.offset.min(self.ids.len().saturating_sub(h));
    }

    pub fn move_by(&mut self, d: isize) {
        if self.ids.is_empty() {
            return;
        }
        let n = self.ids.len() as isize;
        self.cursor = (self.cursor as isize + d).clamp(0, n - 1) as usize;
        self.clamp();
    }
    pub fn home(&mut self) {
        self.cursor = 0;
        self.clamp();
    }
    pub fn end(&mut self) {
        self.cursor = self.ids.len().saturating_sub(1);
        self.clamp();
    }
    pub fn set_cursor(&mut self, c: usize) {
        self.cursor = c;
        self.clamp();
    }

    pub fn toggle(&mut self) {
        if let Some(k) = self.current_key().map(str::to_string) {
            if !self.selected.remove(&k) {
                self.selected.insert(k);
            }
        }
    }
    pub fn select_all(&mut self) {
        for k in &self.keys {
            self.selected.insert(k.clone());
        }
    }
    pub fn clear_sel(&mut self) {
        self.selected.clear();
        self.hidden_selected = 0;
    }
    pub fn is_selected(&self, key: &str) -> bool {
        self.selected.contains(key)
    }
    /// Selection, or the focused item.
    pub fn targets(&self) -> Vec<String> {
        if self.selected.is_empty() {
            self.current_key().map(|k| vec![k.to_string()]).unwrap_or_default()
        } else {
            let mut v: Vec<String> = self.selected.iter().cloned().collect();
            v.sort();
            v
        }
    }
    pub fn set_sort(&mut self, k: SortKey) {
        self.sort = Some(match self.sort {
            Some((old, desc)) if old == k => (k, !desc),
            _ => (k, !matches!(k, SortKey::Name)),
        });
    }
    pub fn sort_label(&self) -> String {
        match self.sort {
            Some((k, d)) if self.filter.is_empty() => format!("{} {}", k.label(), if d { "↓" } else { "↑" }),
            _ if !self.filter.is_empty() => "match".into(),
            _ => String::new(),
        }
    }
}
