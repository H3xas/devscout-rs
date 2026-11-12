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

use std::collections::HashMap;
use std::path::Path;

/// Per-file cache of decoded source lines for one answer.
///
/// The value is `None` for a file that could not be read. The split is on
/// `\n` alone, so a `\r` stays in its line and the verb's own trim step
/// decides what to do with it. One U+FEFF at the start of the decoded text is
/// dropped, so no answer prints a byte-order mark.
pub struct LineCache {
    files: HashMap<String, Option<Vec<String>>>,
    disk_reads: usize,
}

impl Default for LineCache {
    fn default() -> Self {
        Self::new()
    }
}

impl LineCache {
    /// An empty cache for one answer.
    pub fn new() -> Self {
        Self {
            files: HashMap::new(),
            disk_reads: 0,
        }
    }

    /// The lines of `file`, or `None` when the file cannot be read. The file
    /// is read on the first request and kept for every later one.
    pub fn lines(&mut self, root: &Path, file: &str) -> Option<&[String]> {
        if !self.files.contains_key(file) {
            self.disk_reads += 1;
            let lines = crate::repo_path::source_path(root, file)
                .and_then(std::fs::read)
                .ok()
                .map(|bytes| {
                    let text = String::from_utf8_lossy(&bytes);
                    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                    text.split('\n')
                        .map(str::to_string)
                        .collect::<Vec<String>>()
                });
            self.files.insert(file.to_string(), lines);
        }
        self.files.get(file).and_then(|lines| lines.as_deref())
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
