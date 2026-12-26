// The one reader of declaration source lines on the query side.
//
// An indexed file is bytes on disk, and bytes need not form valid UTF-8: one
// stray byte in a comment or a string literal is enough. A strict decode
// rejects that byte and yields no text, so every row and every span the file
// holds would print as empty. The fix is not to look away from the byte but to
// decode the file anyway and show the undecodable sequence as U+FFFD, which is
// what a snippet and a span render.
//
// One answer reads a file at most once. `read`, `find` and `refs` share the
// cache below, so a span file that also holds inbound rows costs one read and
// the three verbs start from the same text.
//
// The bytes read here also say whether the file is still the one `map` read. A
// recorded line of a changed file can hold anything now, so a row keeps the
// recorded place and shows a mark in place of the text.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::content_key::ContentKeys;

use super::index::{DefSite, GraphIndex};

/// What a text row of a changed file shows in place of its source.
pub const CHANGED_SINCE_MAP: &str = "(file changed since map)";

struct CachedFile {
    lines: Option<Vec<String>>,
    changed: bool,
}

/// Per-file cache of decoded source lines for one answer.
///
/// The lines are `None` for a file that could not be read. The split is on
/// `\n` alone, so a `\r` stays in its line and the verb's own trim step
/// decides what to do with it. One U+FEFF at the start of the decoded text is
/// dropped, so no answer prints a byte-order mark.
pub struct LineCache {
    files: HashMap<String, CachedFile>,
    keys: Arc<ContentKeys>,
    disk_reads: usize,
}

impl Default for LineCache {
    fn default() -> Self {
        Self::new()
    }
}

impl LineCache {
    /// An empty cache for one answer that knows no mapped content.
    pub fn new() -> Self {
        Self::with_keys(Arc::default())
    }

    /// An empty cache for one answer from `index`.
    pub fn for_index(index: &GraphIndex) -> Self {
        Self::with_keys(Arc::clone(&index.content_keys))
    }

    /// An empty cache for one answer over the given content keys.
    pub(crate) fn with_keys(keys: Arc<ContentKeys>) -> Self {
        Self {
            files: HashMap::new(),
            keys,
            disk_reads: 0,
        }
    }

    // The file is read on the first request and kept for every later one.
    fn file(&mut self, root: &Path, file: &str) -> &CachedFile {
        if !self.files.contains_key(file) {
            self.disk_reads += 1;
            #[cfg(test)]
            READS.with(|reads| reads.set(reads.get() + 1));
            let path = crate::repo_path::source_path(root, file).ok();
            let bytes = path
                .as_ref()
                .and_then(|path| crate::repo_path::read_regular(path).ok());
            // A link in place of the file is a change, as it is for freshness.
            let linked = self.keys.needs_bytes(file)
                && path.is_some_and(|path| path.symlink_metadata().is_ok_and(|m| m.is_symlink()));
            let changed = self
                .keys
                .changed(file, bytes.as_deref().filter(|_| !linked));
            let lines = bytes.map(|bytes| {
                let text = String::from_utf8_lossy(&bytes);
                let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                text.split('\n')
                    .map(str::to_string)
                    .collect::<Vec<String>>()
            });
            self.files
                .insert(file.to_string(), CachedFile { lines, changed });
        }
        &self.files[file]
    }

    /// The lines of `file`, or `None` when the file cannot be read.
    pub fn lines(&mut self, root: &Path, file: &str) -> Option<&[String]> {
        self.file(root, file).lines.as_deref()
    }

    /// Whether `file` was edited or deleted since the `map` behind this
    /// answer. `false` also stands for a file the index has no key for.
    pub fn changed(&mut self, root: &Path, file: &str) -> bool {
        self.file(root, file).changed
    }

    /// Each file that this answer compared with its recorded content, and
    /// whether it changed since the map.
    pub(crate) fn comparisons(&self) -> impl Iterator<Item = (&str, bool)> {
        let compared = self.files.iter().filter(|(name, _)| self.keys.has(name));
        compared.map(|(name, file)| (name.as_str(), file.changed))
    }

    /// [`LineCache::changed`] for a row that shows a recorded place and no
    /// source. It reads the file only when neither this answer nor the
    /// freshness validation of the call has settled the question.
    pub(crate) fn place_changed(&mut self, root: &Path, file: &str) -> bool {
        (self.files.contains_key(file) || self.keys.needs_bytes(file)) && self.changed(root, file)
    }

    /// `sites` with a mark on each one whose file changed since the map.
    pub(crate) fn marked(&mut self, root: &Path, mut sites: Vec<DefSite>) -> Vec<DefSite> {
        for site in &mut sites {
            site.stale = self.place_changed(root, &site.file);
        }
        sites
    }

    /// The 1-based line `line` of `file`, or `""` when the file cannot be read
    /// or the line is past its end.
    pub fn line(&mut self, root: &Path, file: &str, line: usize) -> &str {
        match self.lines(root, file) {
            Some(lines) if line >= 1 && line <= lines.len() => &lines[line - 1],
            _ => "",
        }
    }

    /// How many files this cache read from disk. The tests that pin one read
    /// per file within one answer read it.
    pub fn disk_reads(&self) -> usize {
        self.disk_reads
    }
}

#[cfg(test)]
thread_local! {
    /// How many source files the caches of this thread read.
    pub(crate) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
