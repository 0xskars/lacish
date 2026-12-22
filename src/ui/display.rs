//! Display-only path and text formatting. Never feed compact paths back into Command.
use crate::library::Entry;
use std::{borrow::Cow, collections::HashMap, path::Path};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) fn clip(text: &str, width: usize) -> Cow<'_, str> {
    if text.width() <= width {
        return text.into();
    }
    let mut remaining = width.saturating_sub(1);
    let end = text
        .grapheme_indices(true)
        .find(|(_, g)| {
            if g.width() > remaining {
                return true;
            }
            remaining -= g.width();
            false
        })
        .map_or(text.len(), |(i, _)| i);
    format!("{}…", &text[..end]).into()
}

pub(super) fn suffix(path: &str, depth: usize) -> String {
    #[cfg(windows)]
    let normalized = path.replace('\\', "/");
    #[cfg(not(windows))]
    let normalized = path.to_owned();
    let path = normalized.trim_end_matches('/');
    if path.is_empty() {
        return "/".into();
    }
    match path.rmatch_indices('/').nth(depth.saturating_sub(1)) {
        Some((i, _)) if i > 0 => format!("…{}", &path[i..]),
        _ => path.to_owned(),
    }
}

// Expand only ambiguous suffixes. This runs when entries change, never per keystroke.
pub(super) fn directories(entries: &[Entry]) -> Vec<String> {
    let mut depths: HashMap<&str, usize> = entries.iter().map(|e| (e.cwd.as_str(), 1)).collect();
    let mut paths: Vec<_> = depths.keys().copied().collect();
    paths.sort_unstable_by(|a, b| a.rsplit(['/', '\\']).cmp(b.rsplit(['/', '\\'])));
    for pair in paths.windows(2) {
        let common = pair[0]
            .rsplit(['/', '\\'])
            .zip(pair[1].rsplit(['/', '\\']))
            .take_while(|(a, b)| a == b)
            .count();
        for &p in pair {
            depths.entry(p).and_modify(|n| *n = (*n).max(common + 1));
        }
    }
    entries
        .iter()
        .map(|e| suffix(&e.cwd, depths[e.cwd.as_str()]))
        .collect()
}

fn relative(entry: &Entry) -> String {
    let script = Path::new(&entry.script);
    let cwd = Path::new(&entry.cwd);
    if let Ok(local) = script.strip_prefix(cwd) {
        return format!("./{}", local.display());
    }
    // Resolve the directory before using '..': a symlink's parent may not be its target's parent.
    if let Ok(base) = cwd.canonicalize()
        && let Some(parent) = base.parent()
        && let Ok(sibling) = script.strip_prefix(parent)
    {
        return format!("../{}", sibling.display());
    }
    entry.script.clone()
}

pub(super) fn command(entry: &Entry, width: usize) -> Vec<String> {
    let script = relative(entry);
    let mut lines = Vec::new();
    let mut line = "$ ".to_string();
    let words = std::iter::once(entry.interpreter.as_str())
        .filter(|s| !s.is_empty())
        .chain(std::iter::once(script.as_str()))
        .chain(entry.args.iter().map(String::as_str));
    let mut words = words.peekable();
    while let Some(word) = words.next() {
        let word = shell_words::quote(word);
        let extra = if words.peek().is_some() { 2 } else { 0 };
        if !line.ends_with(' ') && line.width() + 1 + word.width() + extra > width {
            line.push_str(" \\");
            lines.push(line);
            line = "     ".into();
        }
        if !line.ends_with(' ') {
            line.push(' ');
        }
        line.push_str(&word);
    }
    lines.push(line);
    lines
}

// Break by cells, not words: whitespace inside quoted arguments must survive a wrap.
pub(super) fn chunks(mut text: &str, width: usize) -> Vec<&str> {
    let mut result = Vec::new();
    let mut length = 0;
    let mut cells = 0;
    for g in text.graphemes(true) {
        let size = g.width();
        if cells + size > width {
            result.push(&text[..length]);
            text = &text[length..];
            length = 0;
            cells = 0;
        }
        length += g.len();
        cells += size;
    }
    result.push(text);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_leaf_keeps_the_distinct_parent_even_after_filtering() {
        let entries: Vec<Entry> = [
            "/root/west/store",
            "/root/east/store",
            "/root/west/store",
            "/root/shop",
        ]
        .iter()
        .map(|cwd| {
            serde_json::from_value(serde_json::json!({"name":"Same","cwd":cwd,
                "script":"/x","tags":"","description":"","interpreter":"sh","args":[]}))
            .unwrap()
        })
        .collect();
        assert_eq!(
            directories(&entries),
            ["…/west/store", "…/east/store", "…/west/store", "…/shop"]
        );
    }

    #[test]
    fn full_preview_preserves_quotes_spaces_and_wide_graphemes() {
        let text = "sh '/工具/Cafe\u{301}  report' 'line  two' ''";
        let lines = chunks(text, 8);
        assert!(lines.iter().all(|line| line.width() <= 8));
        assert_eq!(lines.concat(), text);
        assert_eq!(clip("工具商店", 5), "工具…");
    }
}
