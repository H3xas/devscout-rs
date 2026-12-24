// Source enumeration: skip set, extension set, and a deterministic ordering.
// The order feeds artifact determinism, so it is load-bearing.
//
// ## Ordering semantics (load-bearing)
//
// `fs::read_dir` yields directory entries in an unspecified, platform-dependent
// order, so this walk sorts each directory's entries by `file_name()` before
// recursing/emitting. `OsString`/`str` `Ord` is byte-wise UTF-8 comparison,
// which orders mixed case the ASCII way ("Banana" before "apple" -- 'B' 0x42 <
// 'a' 0x61). The result is a stable, sorted depth-first pre-order that does not
// depend on the underlying filesystem's native order.
//
// Directories and files are NOT grouped separately -- a single sorted pass over
// one `read_dir` call interleaves them by name, and a directory's full subtree
// is walked (recursion) before the parent moves to the next sibling, i.e. plain
// sorted depth-first pre-order.
//
// ## Edge cases
//
// - **Symlinks are neither followed nor emitted.**
//   `std::fs::DirEntry::file_type()` reflects the directory entry's own type
//   without following it, so a symlink entry has `is_symlink() == true` and
//   matches neither `is_dir()` nor `is_file()` below -- a symlinked dir is
//   never recursed into and a symlinked file is never emitted, by construction.
//   Caveat: this is about symlink ENTRIES encountered *while listing a
//   directory*. A symlink passed as a `dirs` scope element behaves differently
//   -- see next point.
// - **A `dirs` scope element that is itself a symlink IS followed**, because
//   `Path::exists()` and `fs::read_dir()` resolve the given path the normal OS
//   way (`stat`, not `lstat`, on the path itself). Noted so the asymmetry with
//   the in-listing case above isn't mistaken for a bug.
// - **Unreadable directory fails the whole call.** `read_dir` on a
//   permission-denied dir returns an `io::Error`, which `?` propagates -- one
//   unreadable directory fails the entire `list_source_files` call with no
//   partial result.
// - **A `dirs` element that is a file, not a directory, also fails**
//   (`NotADirectory`-flavored `io::Error` from `read_dir`, propagated by `?`).
// - **Hidden dotfiles/dirs are walked normally.** Only the exact names in
//   `SKIP_DIRS` are skipped (notably `.git` and `.scout`); any other dotdir
//   (e.g. `.dotdir/`) is recursed into and dotfiles are subject to the same
//   extension check as anything else -- a bare dotfile with no extension after
//   the leading dot, e.g. `.gitignore`, has its whole name treated as the
//   "extension" (last `.` at index 0) and never matches `SOURCE_EXT`.
// - **Nonexistent `dirs` scope elements are silently skipped**
//   (`Path::exists()` is false -> no error).
//
// ## The ignore set
//
// In a Git root, an untracked path Git ignores is skipped before `SKIP_DIRS` is
// even consulted: a scope element, a directory before it is read, and a file
// before it is emitted. Tracked files are never in that set, so a checked-in
// source under an ignored pattern stays indexed, and a root with no `.git`
// entry walks by the fixed name list alone. See `ignored.rs` for the rule and
// its fail-closed query.

mod ignored;

pub(crate) use ignored::{submodules, ProjectIgnore};
pub use ignored::{IgnoreQueryError, Ignored};

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::path::Path;

use crate::layout;
use crate::repo_path::RepoPath;

/// Directory names skipped outright (and never recursed into), regardless
/// of depth. Exact-name match against a single path component -- not a
/// glob, not a suffix/prefix match.
pub const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    layout::FALLBACK_DIR,
    "bin",
    "obj",
    "dist",
    "coverage",
    ".next",
    "target",
];

/// File extensions (including the leading dot) eligible for inclusion.
/// Case-sensitive, exact match on the substring from the *last* `.` in the
/// file name onward.
pub const SOURCE_EXT: &[&str] = &[
    ".ts", ".tsx", ".js", ".jsx", ".mts", ".cts", ".mjs", ".cjs", ".cs", ".rs", ".json", ".md",
    ".xaml", ".resw", ".resx", ".html",
];

/// Enumerates source files (`SOURCE_EXT`) under each scope directory.
///
/// `root` must already be an absolute, normalized path (the caller's
/// responsibility; root discovery always hands back an absolute path). Thin
/// wrapper over `list_files_with_ext`; see that function for the full
/// scope-resolution, ordering, symlink, ignore-set and error-propagation
/// contract (identical here, just pinned to the source extension set).
pub fn list_source_files(
    root: &Path,
    dirs: &[String],
    ignored: &Ignored,
) -> io::Result<Vec<String>> {
    list_files_with_ext(root, dirs, SOURCE_EXT, ignored)
}

/// Matches paths admitted by map so freshness tracks changes to the same files.
pub(crate) fn is_map_file(path: &RepoPath) -> bool {
    has_extension(path, SOURCE_EXT) || path.is_manifest_settings_file()
}

/// The files `map` reads, with settings whose extensions fall outside the
/// ordinary source set, and how many files of each type in
/// [`UNREAD_EXT`](crate::index_coverage::UNREAD_EXT) the same walk passed.
pub(crate) fn list_map_files_and_unread(
    root: &Path,
    dirs: &[String],
    ignored: &Ignored,
) -> io::Result<(Vec<String>, BTreeMap<String, u64>)> {
    let seen = list_matching_files(root, dirs, ignored, |path| {
        is_map_file(path) || unread_extension(path.bytes()).is_some()
    })?;
    let mut unread: BTreeMap<String, u64> = BTreeMap::new();
    let mut counted = HashSet::new();
    let mut files = Vec::with_capacity(seen.len());
    for file in seen {
        match RepoPath::from_key(&file)
            .ok()
            .and_then(|path| unread_extension(path.bytes()))
        {
            // Scopes can overlap, and a file counts once.
            Some(ext) if !counted.contains(&file) => {
                *unread.entry(ext.to_string()).or_default() += 1;
                counted.insert(file);
            }
            Some(_) => {}
            None => files.push(file),
        }
    }
    Ok((files, unread))
}

/// The unread type of a file, whatever the case of its extension.
fn unread_extension(path: &[u8]) -> Option<&'static str> {
    crate::index_coverage::UNREAD_EXT.into_iter().find(|ext| {
        path.len()
            .checked_sub(ext.len())
            .is_some_and(|at| path[at..].eq_ignore_ascii_case(ext.as_bytes()))
    })
}

fn has_extension(path: &RepoPath, exts: &[&str]) -> bool {
    exts.iter()
        .any(|ext| path.bytes().ends_with(ext.as_bytes()))
}

/// Enumerates files under each scope directory whose extension matches `exts`.
///
/// The extension (including the leading dot) is matched against the
/// substring from the file name's *last* `.` onward -- same rule as
/// `SOURCE_EXT`.
///
/// `dirs` elements are directory-scope names relative to `root`; `"."` means
/// `root` itself. Returns repo-relative (`/`-joined) paths in the deterministic
/// sorted depth-first order described in the module docs -- one call walks
/// each directory tree once, so a mixed `exts` list comes back interleaved in
/// that same per-directory sorted order rather than grouped by extension.
///
/// Returns `Err` and abandons the whole call on the first unreadable directory
/// or non-directory scope element (see module docs). A nonexistent `dirs`
/// scope element is silently skipped, not an error (also module docs).
///
/// A path `ignored` covers is skipped as well: `dirs` elements and directories
/// before they are read, files before they are emitted. An empty set skips
/// nothing and costs nothing -- no relative path is computed for it.
pub fn list_files_with_ext(
    root: &Path,
    dirs: &[String],
    exts: &[&str],
    ignored: &Ignored,
) -> io::Result<Vec<String>> {
    list_matching_files(root, dirs, ignored, |path| has_extension(path, exts))
}

fn list_matching_files(
    root: &Path,
    dirs: &[String],
    ignored: &Ignored,
    matches: impl Fn(&RepoPath) -> bool,
) -> io::Result<Vec<String>> {
    let common = crate::repo::find_repo_root(root).and_then(|r| crate::repo::git_common_dir(&r));
    let mut out = Vec::new();
    for d in dirs {
        if d != "." && ignored.covers(d) {
            continue;
        }
        let abs = if d == "." {
            root.to_path_buf()
        } else {
            root.join(d)
        };
        // A scope can start below the boundary that recursion would otherwise encounter.
        if abs
            .ancestors()
            .take_while(|p| *p != root)
            .any(|p| p.starts_with(root) && same_repository_worktree(p, common.as_deref()))
        {
            continue;
        }
        if abs.exists() {
            walk_with(root, &abs, &matches, ignored, common.as_deref(), &mut out)?;
        }
    }
    Ok(out)
}

fn walk_with(
    root: &Path,
    dir: &Path,
    matches: &impl Fn(&RepoPath) -> bool,
    ignored: &Ignored,
    common: Option<&Path>,
    out: &mut Vec<String>,
) -> io::Result<()> {
    if dir != root && same_repository_worktree(dir, common) {
        return Ok(());
    }
    let mut entries: Vec<DirEntry> = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    // Sort each directory's entries by name for a deterministic order (see
    // module docs). `OsStr`'s `Ord` is byte-wise UTF-8 comparison.
    entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

    for entry in entries {
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        if file_type.is_dir() {
            if is_skip_dir(&name) {
                continue;
            }
            if is_ignored(root, &entry.path(), ignored) {
                continue;
            }
            walk_with(root, &entry.path(), matches, ignored, common, out)?;
        } else if file_type.is_file() {
            let rel = RepoPath::relative_to(root, &entry.path())?;
            if matches(&rel) {
                if is_ignored(root, &entry.path(), ignored) {
                    continue;
                }
                out.push(rel.key());
            }
        }
        // Symlinks (file_type.is_symlink()) match neither arm above and
        // are silently skipped -- see module docs.
    }
    Ok(())
}

fn same_repository_worktree(dir: &Path, common: Option<&Path>) -> bool {
    common.is_some_and(|common| {
        common.is_dir() && crate::repo::git_common_dir(dir).as_deref() == Some(common)
    })
}

// The empty-set fast path: `repo::rel_path` resolves both paths, so it is only
// worth computing when there is a set to test against.
fn is_ignored(root: &Path, path: &Path, ignored: &Ignored) -> bool {
    !ignored.is_empty()
        && crate::repo_path::RepoPath::relative_to(root, path)
            .is_ok_and(|rel| ignored.covers_bytes(rel.bytes()))
}

fn is_skip_dir(name: &OsStr) -> bool {
    match name.to_str() {
        Some(s) => SKIP_DIRS.contains(&s),
        // A non-UTF-8 directory name can never equal any (UTF-8, ASCII)
        // SKIP_DIRS entry.
        None => false,
    }
}

// The substring from the last `.` in `name` to the end, or `""` if `name` has
// no `.`.

/// Detailed variant of `default_purpose`, exposing whether the returned line
/// came from the comment-marker branch (`match_comment`). `mapcmd.rs`'s TS/JS
/// dispatch needs `is_comment` to decide whether an AST purpose gets a leading
/// comment-text prefix.
pub struct DefaultPurposeDetail {
    /// The text value.
    pub text: String,
    /// The is comment value.
    pub is_comment: bool,
}

/// Best-effort heuristic purpose line from a source file's first 15 non-blank
/// lines, plus whether that line was comment-derived. Returns `("", false)` for
/// an unreadable file, or when no qualifying line is found (the latter is
/// actually unreachable in practice, see below).
///
/// Decode is lossy so a strict UTF-8 read cannot drop real files carrying stray
/// non-UTF-8 bytes (seen in the wild in comments).
pub fn default_purpose_detailed(root: &Path, rel: &str) -> DefaultPurposeDetail {
    match crate::repo_path::source_path(root, rel).and_then(fs::read) {
        Ok(bytes) => default_purpose_detailed_in(&String::from_utf8_lossy(&bytes)),
        Err(_) => DefaultPurposeDetail {
            text: String::new(),
            is_comment: false,
        },
    }
}

/// [`default_purpose_detailed`] over bytes the caller already read.
///
/// A `map` that hashes a file derives its heuristic purpose from the same bytes
/// the digest describes, instead of reading the file again.
#[must_use]
pub fn default_purpose_detailed_in(text: &str) -> DefaultPurposeDetail {
    for raw in text.split('\n').take(15) {
        // `char::is_whitespace` does not include U+FEFF (ZWNBSP/BOM), so a
        // BOM-prefixed first line would keep the BOM in the purpose text
        // without stripping it explicitly here.
        let line = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}');
        if line.is_empty() {
            continue;
        }
        if let Some(m) = match_comment(line) {
            return DefaultPurposeDetail {
                text: truncate(m),
                is_comment: true,
            };
        }
        if starts_with_namespace_ws(line) {
            return DefaultPurposeDetail {
                text: truncate(line),
                is_comment: false,
            };
        }
        if starts_with_any(
            line,
            &[
                "export",
                "public",
                "class",
                "interface",
                "def ",
                "function ",
            ],
        ) {
            return DefaultPurposeDetail {
                text: truncate(line),
                is_comment: false,
            };
        }
        // This unconditional fall-through returns the first non-blank line
        // regardless of whether any pattern above matched -- so the loop never
        // advances past line 1 in practice, and the final `return ""` after the
        // loop is dead code for any file with at least one non-blank line among
        // the first 15. Kept as-is deliberately.
        return DefaultPurposeDetail {
            text: truncate(line),
            is_comment: false,
        };
    }
    DefaultPurposeDetail {
        text: String::new(),
        is_comment: false,
    }
}

/// The heuristic purpose line for a source file -- `default_purpose_detailed(..).text`.
pub fn default_purpose(root: &Path, rel: &str) -> String {
    default_purpose_detailed(root, rel).text
}

// Matches a leading `//`, `///`, `*`, or `#` (no other leading whitespace,
// since `line` is already trimmed), then optional whitespace, then a required
// non-empty remainder.
fn match_comment(line: &str) -> Option<&str> {
    let rest = if let Some(r) = line.strip_prefix("///") {
        r
    } else if let Some(r) = line.strip_prefix("//") {
        r
    } else if let Some(r) = line.strip_prefix('*') {
        r
    } else if let Some(r) = line.strip_prefix('#') {
        r
    } else {
        return None;
    };
    let trimmed = rest.trim_start();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

// Matches exactly the literal keyword "namespace" followed by at least one
// whitespace character.
fn starts_with_namespace_ws(line: &str) -> bool {
    line.strip_prefix("namespace")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
}

fn starts_with_any(line: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| line.starts_with(p))
}

fn truncate(s: &str) -> String {
    // Cap at 100 characters, replacing the tail past 97 with "...". Length is
    // counted in `char`s (Unicode scalar values).
    let char_count = s.chars().count();
    if char_count > 100 {
        let truncated: String = s.chars().take(97).collect();
        format!("{truncated}...")
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(label: &str) -> crate::test_process::TestPath {
        crate::test_process::fresh_dir(&format!("scout-walk-test-{label}"))
    }

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(path, contents).expect("write file");
    }

    #[test]
    fn skips_configured_dirs_and_filters_by_extension() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("basic");
            write_file(&root.join("src/a.ts"), "export const x = 1;\n");
            write_file(
                &root.join("src/sub/b.cs"),
                "namespace Foo.Bar;\nclass B {}\n",
            );
            write_file(&root.join("src/node_modules/pkg/c.js"), "ignored");
            write_file(&root.join("src/bin/d.ts"), "ignored");

            let mut files =
                list_source_files(&root, &["src".to_string()], &Ignored::default()).unwrap();
            files.sort();
            assert_eq!(
                files,
                vec!["src/a.ts".to_string(), "src/sub/b.cs".to_string()]
            );
        })
    }

    #[test]
    fn rust_files_are_listed_and_a_target_directory_is_still_skipped() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("rust");
            write_file(&root.join("src/lib.rs"), "pub fn f() {}\n");
            write_file(&root.join("src/cli/args.rs"), "pub struct Args;\n");
            write_file(&root.join("target/debug/build/out.rs"), "ignored");
            write_file(&root.join("src/lib.rs.bak"), "ignored");

            let mut files =
                list_source_files(&root, &[".".to_string()], &Ignored::default()).unwrap();
            files.sort();
            assert_eq!(
                files,
                vec!["src/cli/args.rs".to_string(), "src/lib.rs".to_string()]
            );
        })
    }

    #[test]
    fn module_suffixes_are_listed_and_a_case_mismatch_is_not() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("module-ext");
            write_file(&root.join("src/a.mjs"), "export const a = 1;\n");
            write_file(&root.join("src/b.cjs"), "module.exports = {};\n");
            write_file(&root.join("src/c.mts"), "export const c = 1;\n");
            write_file(&root.join("src/d.cts"), "export const d = 1;\n");
            write_file(&root.join("src/e.MJS"), "export const e = 1;\n");
            write_file(&root.join("src/f.mjsx"), "export const f = 1;\n");

            let mut files =
                list_source_files(&root, &["src".to_string()], &Ignored::default()).unwrap();
            files.sort();
            assert_eq!(
                files,
                vec![
                    "src/a.mjs".to_string(),
                    "src/b.cjs".to_string(),
                    "src/c.mts".to_string(),
                    "src/d.cts".to_string(),
                ]
            );
        })
    }

    #[test]
    fn list_files_with_ext_lists_csproj_files_in_the_same_deterministic_order_as_source_files() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("ext-order");
            // Interleave `.cs` and `.csproj` names so a naive "group by
            // extension" implementation would disagree with plain sorted
            // depth-first order, but a shared `walk_with` would not.
            write_file(&root.join("src/A/A.cs"), "class A {}\n");
            write_file(&root.join("src/A/A.csproj"), "<Project />\n");
            write_file(&root.join("src/B.csproj"), "<Project />\n");
            write_file(&root.join("src/Z.cs"), "class Z {}\n");
            write_file(&root.join("src/bin/Skip.csproj"), "ignored");

            let sources =
                list_source_files(&root, &["src".to_string()], &Ignored::default()).unwrap();
            let csproj = list_files_with_ext(
                &root,
                &["src".to_string()],
                &[".csproj"],
                &Ignored::default(),
            )
            .unwrap();

            assert_eq!(
                sources,
                vec!["src/A/A.cs".to_string(), "src/Z.cs".to_string()]
            );
            assert_eq!(
                csproj,
                vec!["src/A/A.csproj".to_string(), "src/B.csproj".to_string()]
            );

            // Both extension sets in one pass come back in the same sorted
            // depth-first interleaving as the source-only and csproj-only lists
            // above, not grouped by extension.
            let mixed = list_files_with_ext(
                &root,
                &["src".to_string()],
                &[".cs", ".csproj"],
                &Ignored::default(),
            )
            .unwrap();
            assert_eq!(
                mixed,
                vec![
                    "src/A/A.cs".to_string(),
                    "src/A/A.csproj".to_string(),
                    "src/B.csproj".to_string(),
                    "src/Z.cs".to_string(),
                ]
            );
        })
    }

    #[test]
    fn default_purpose_extracts_leading_comment_and_namespace() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("purpose");
            write_file(
                &root.join("src/a.ts"),
                "// Handles group creation\nexport const x = 1;\n",
            );
            write_file(
                &root.join("src/sub/b.cs"),
                "namespace Foo.Bar;\nclass B {}\n",
            );

            let a = default_purpose(&root, "src/a.ts");
            assert!(a.to_lowercase().contains("group creation"), "got {a:?}");

            let b = default_purpose(&root, "src/sub/b.cs");
            assert!(b.contains("Foo.Bar"), "got {b:?}");
        })
    }

    // -- default_purpose_detailed's is_comment flag ------------------------

    #[test]
    fn default_purpose_detailed_flags_a_comment_derived_match() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("purpose-detailed-comment");
            write_file(
                &root.join("src/a.ts"),
                "// Handles group creation\nexport const x = 1;\n",
            );
            let d = default_purpose_detailed(&root, "src/a.ts");
            assert!(
                d.is_comment,
                "leading `//` line must be flagged comment-derived"
            );
            assert!(
                d.text.to_lowercase().contains("group creation"),
                "got {:?}",
                d.text
            );
            assert_eq!(default_purpose(&root, "src/a.ts"), d.text);
        })
    }

    #[test]
    fn default_purpose_detailed_does_not_flag_a_code_first_line() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("purpose-detailed-code");
            write_file(
                &root.join("src/a.ts"),
                "export const x = 1;\n// a comment on line 2, never reached\n",
            );
            let d = default_purpose_detailed(&root, "src/a.ts");
            assert!(
                !d.is_comment,
                "a code first line must not be flagged comment-derived"
            );
            assert_eq!(d.text, "export const x = 1;");
        })
    }

    #[test]
    fn default_purpose_detailed_on_unreadable_file_is_empty_and_not_comment() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("purpose-detailed-missing");
            let d = default_purpose_detailed(&root, "src/does-not-exist.ts");
            assert_eq!(d.text, "");
            assert!(!d.is_comment);
        })
    }

    #[test]
    fn skip_dir_names_are_exact_match_only() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("skip-exact");
            // "bin2" is not "bin" -- must be walked, not skipped.
            write_file(&root.join("bin2/kept.ts"), "kept");
            write_file(&root.join("bin/dropped.ts"), "dropped");

            let files = list_source_files(&root, &[".".to_string()], &Ignored::default()).unwrap();
            assert_eq!(files, vec!["bin2/kept.ts".to_string()]);
        })
    }

    #[test]
    fn nonexistent_scope_element_is_skipped_silently() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("nonexistent");
            write_file(&root.join("src/a.ts"), "x");

            let files = list_source_files(
                &root,
                &["src".to_string(), "does-not-exist".to_string()],
                &Ignored::default(),
            )
            .unwrap();
            assert_eq!(files, vec!["src/a.ts".to_string()]);
        })
    }

    #[test]
    fn symlinked_entries_are_neither_followed_nor_emitted() {
        crate::test_process::run_test(None, || {
            let root = scratch_dir("symlinks");
            write_file(&root.join("real/real.ts"), "real");
            write_file(&root.join("outside.ts"), "outside");

            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                symlink(root.join("real"), root.join("linkdir")).unwrap();
                symlink(root.join("outside.ts"), root.join("linkfile.ts")).unwrap();
                symlink(root.join("does-not-exist"), root.join("broken.ts")).unwrap();

                let mut files =
                    list_source_files(&root, &[".".to_string()], &Ignored::default()).unwrap();
                files.sort();
                assert_eq!(
                    files,
                    vec!["outside.ts".to_string(), "real/real.ts".to_string()]
                );
            }
        })
    }

    #[test]
    fn unreadable_directory_propagates_as_error() {
        crate::test_process::run_test(None, || {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;

                let root = scratch_dir("unreadable");
                write_file(&root.join("readable/a.ts"), "x");
                write_file(&root.join("noperm/b.ts"), "x");
                fs::set_permissions(root.join("noperm"), fs::Permissions::from_mode(0o000))
                    .unwrap();

                let result = list_source_files(&root, &[".".to_string()], &Ignored::default());
                assert!(result.is_err(), "expected an error, got {result:?}");

                // Restore perms so the scratch dir can be cleaned up.
                fs::set_permissions(root.join("noperm"), fs::Permissions::from_mode(0o755))
                    .unwrap();
            }
        })
    }
}
