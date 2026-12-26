//! The crate's one Git ignore reader.
//!
//! Build output landing in a directory the fixed [`SKIP_DIRS`](super::SKIP_DIRS)
//! list does not name (`build/`, `lib/`, `out/`) duplicates a source
//! definition, and a bare-name query then cannot say which one it means. The
//! rule that keeps them out is Git's own: one
//! `git ls-files --others --ignored --exclude-standard --directory -z` per walk
//! over the scope's pathspecs answers with the complete set, so nested
//! `.gitignore` files, negations, `core.excludesFile` and the tracked-file
//! exception need no parser of ours and cannot drift from what Git does.
//!
//! A root with no `.git` entry keeps the fixed-name walk and spawns nothing.
//! In a Git root the answer is fail-closed: a spawn failure, a non-zero exit,
//! or a record this reader cannot parse (an interior empty record,
//! an absolute path, one carrying an empty, `.` or `..` component, or a
//! final record left unterminated by truncated output) is one error and never a
//! partial set, so no caller mistakes "could not check" for "nothing is
//! ignored".
//!
//! `--no-optional-locks` keeps the query from taking `index.lock` out from
//! under a user running Git in the same tree, the same reason the status reader
//! sets it.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Output, Stdio};

/// The command this module's error message names, and the one it runs.
const QUERY: &str = "git ls-files --others --ignored --exclude-standard --directory";

/// The untracked paths Git reports as ignored for one walk's scope, split into
/// the directory records (`build/`) and the file records (`lib/slug.js`).
///
/// Empty for a root with no `.git` entry: the walk then applies its fixed
/// [`SKIP_DIRS`](super::SKIP_DIRS) list alone, exactly as it did before this
/// reader existed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Ignored {
    dirs: HashSet<Vec<u8>>,
    files: HashSet<Vec<u8>>,
}

/// Why the ignore query produced no usable set. One catch-all: every cause
/// leaves through the same refusal so no caller can narrow an index on a
/// half-read answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreQueryError(String);

impl fmt::Display for IgnoreQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ignore query failed ({QUERY}): {}", self.0)
    }
}

impl std::error::Error for IgnoreQueryError {}

/// Every caller leaves through its existing `io::Result` path.
impl From<IgnoreQueryError> for io::Error {
    fn from(e: IgnoreQueryError) -> io::Error {
        io::Error::other(e.to_string())
    }
}

impl Ignored {
    /// Git's ignored set under `root` for `scope`, `"."` meaning the whole
    /// root -- same scope convention as [`list_source_files`](super::list_source_files).
    ///
    /// The query covers the scope's own pathspecs plus the ancestor
    /// `.csproj`/`Directory.Build.props` pathspecs model discovery reads, so
    /// every walk consumer inside one `map` can be handed the same set and no
    /// consumer can admit a path another one skipped.
    ///
    /// # Errors
    ///
    /// [`IgnoreQueryError`] when the root has a `.git` entry and Git cannot be
    /// run, exits non-zero, or answers with a record this reader cannot parse.
    pub fn for_scope(root: &Path, scope: &[String]) -> Result<Ignored, IgnoreQueryError> {
        if !root.join(".git").exists() {
            return Ok(Ignored::default());
        }
        let mut cmd = crate::git_command::git();
        cmd.arg("-C")
            .arg(crate::repo::git_path(root).as_os_str())
            .args([
                "--no-optional-locks",
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "-z",
                "--",
            ]);
        for spec in query_pathspecs(scope) {
            cmd.arg(spec);
        }
        let output = cmd
            .stdin(Stdio::null())
            .output()
            .map_err(|e| IgnoreQueryError(format!("could not run git: {e}")))?;
        if !output.status.success() {
            return Err(IgnoreQueryError(refusal(&output)));
        }
        Self::parse(&output.stdout)
    }

    /// Splits a NUL-separated `git ls-files` answer into the two sets.
    ///
    /// Git terminates every record, so an answer whose last byte is not that
    /// terminator is truncated output, and reading its tail as a record would
    /// be reading a path Git never reported. The empty piece a trailing NUL
    /// leaves behind is the only one dropped; an empty record anywhere else is
    /// one of the malformed answers.
    fn parse(bytes: &[u8]) -> Result<Ignored, IgnoreQueryError> {
        let records: Vec<&[u8]> = match bytes.split_last() {
            None => Vec::new(),
            Some((0, rest)) => rest.split(|b| *b == 0).collect(),
            Some(_) => return Err(unreadable()),
        };
        let mut ignored = Ignored::default();
        for record in records {
            let (rel, is_dir) = match record.strip_suffix(b"/") {
                Some(dir) => (dir, true),
                None => (record, false),
            };
            if !is_repo_relative(rel) {
                return Err(unreadable());
            }
            let target = if is_dir {
                &mut ignored.dirs
            } else {
                &mut ignored.files
            };
            target.insert(rel.to_vec());
        }
        Ok(ignored)
    }

    /// Whether nothing is ignored, either because this is not a Git root or
    /// because the answer was empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.dirs.is_empty() && self.files.is_empty()
    }

    /// Whether `rel`, a `/`-joined repo-relative path, is in the set: either a
    /// file record for exactly that path, or a directory record for it or for
    /// any of its ancestors.
    ///
    /// Component boundaries hold, so a `build/` record never covers
    /// `buildx/`.
    #[must_use]
    pub fn covers(&self, rel: &str) -> bool {
        self.covers_bytes(rel.as_bytes())
    }

    /// Matches native repository-relative bytes without a display conversion.
    #[must_use]
    pub fn covers_bytes(&self, rel: &[u8]) -> bool {
        if self.files.contains(rel) || self.dirs.contains(rel) {
            return true;
        }
        let mut cur = rel;
        while let Some(i) = cur.iter().rposition(|b| *b == b'/') {
            cur = &cur[..i];
            if self.dirs.contains(cur) {
                return true;
            }
        }
        false
    }
}

pub(crate) struct ProjectIgnore<'a> {
    root: &'a Path,
    query: Option<IgnoreProcess>,
    unusable: bool,
    in_git: Option<bool>,
}

impl<'a> ProjectIgnore<'a> {
    pub(crate) fn new(root: &'a Path) -> Self {
        Self {
            root,
            query: None,
            unusable: false,
            in_git: None,
        }
    }

    pub(crate) fn allows(&mut self, rel: &str) -> bool {
        if self.unusable || !eligible(self.root, rel) {
            return false;
        }
        let in_git = self.root.join(".git").exists();
        if *self.in_git.get_or_insert(in_git) != in_git {
            self.unusable = true;
            return false;
        }
        if !in_git {
            return true;
        }
        let Some(policy_path) = policy_path(rel) else {
            return false;
        };
        if !policy_path.is_empty() && !eligible(self.root, policy_path) {
            return false;
        }
        match self.check(rel, policy_path) {
            Ok(allowed) => allowed,
            Err(_) => {
                self.unusable = true;
                self.query.take();
                false
            }
        }
    }

    fn check(&mut self, rel: &str, policy_path: &str) -> io::Result<bool> {
        if self.query.is_none() {
            self.query = Some(IgnoreProcess::start(self.root)?);
        }
        self.query
            .as_mut()
            .expect("project ignore process started")
            .allows(self.root, rel, policy_path)
    }

    pub(crate) fn certify(&mut self) -> io::Result<()> {
        if self.unusable {
            return Err(io::Error::other("project ignore policy could not be read"));
        }
        if self
            .in_git
            .is_some_and(|present| present != self.root.join(".git").exists())
        {
            return Err(io::Error::other("project ignore policy changed"));
        }
        if let Some(mut query) = self.query.take() {
            query.finish(self.root)?;
        }
        Ok(())
    }
}

fn eligible(root: &Path, rel: &str) -> bool {
    if !is_repo_relative(rel.as_bytes()) || rel.as_bytes().contains(&0) {
        return false;
    }
    let mut path = root.to_path_buf();
    for component in Path::new(rel).components() {
        let Component::Normal(name) = component else {
            return false;
        };
        path.push(name);
        if fs::symlink_metadata(&path).is_ok_and(|entry| entry.is_symlink()) {
            return false;
        }
    }
    true
}

// An unsupported pathspec aborts Git's entire stream. Classify that refusal
// without asking Git, and stamp the ancestors Git visits for accepted magic.
fn policy_path(rel: &str) -> Option<&str> {
    let literal = std::env::var("GIT_LITERAL_PATHSPECS").is_ok_and(|value| {
        value.eq_ignore_ascii_case("true")
            || value.eq_ignore_ascii_case("yes")
            || value.eq_ignore_ascii_case("on")
            || value.parse::<i64>().is_ok_and(|number| number != 0)
    });
    let Some(magic) = rel.strip_prefix(':').filter(|_| !literal) else {
        return Some(rel);
    };
    if let Some(long) = magic.strip_prefix('(') {
        let (flags, path) = long.split_once(')')?;
        return flags
            .split(',')
            .all(|flag| flag.is_empty() || flag == "top")
            .then_some(path);
    }
    let path = magic.trim_start_matches('/');
    let supported = !path.starts_with(|c| "!\"#%&'(,-;<=>@^_`~".contains(c));
    supported.then(|| path.strip_prefix(':').unwrap_or(path))
}

struct IgnoreProcess {
    child: Child,
    stdout: BufReader<ChildStdout>,
    policy: Policy,
    gitlinks: HashSet<Vec<u8>>,
    ancestors: BTreeMap<PathBuf, Option<FileStamp>>,
}

impl IgnoreProcess {
    fn start(root: &Path) -> io::Result<Self> {
        // Git retains index and excludes state while it serves the stream.
        let policy = Policy::read(root)?;
        let gitlinks = gitlinks(root)?;
        let mut child = git(root)
            .args(["check-ignore", "--stdin", "-z", "-v", "-n"])
            .env("GIT_FLUSH", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = BufReader::new(child.stdout.take().expect("piped git stdout"));
        Ok(Self {
            child,
            stdout,
            policy,
            gitlinks,
            ancestors: BTreeMap::new(),
        })
    }

    fn allows(&mut self, root: &Path, rel: &str, policy_path: &str) -> io::Result<bool> {
        let parents = Path::new(policy_path).ancestors().skip(1);
        for parent in parents {
            if self
                .gitlinks
                .contains(parent.as_os_str().as_encoded_bytes())
            {
                return Ok(false);
            }
            let ignore = root.join(parent).join(".gitignore");
            if let std::collections::btree_map::Entry::Vacant(slot) = self.ancestors.entry(ignore) {
                let stamp = file_stamp(slot.key())?;
                slot.insert(stamp);
            }
        }

        let stdin = self.child.stdin.as_mut().expect("piped git stdin");
        stdin.write_all(rel.as_bytes())?;
        stdin.write_all(b"\0")?;
        ignore_answer(&mut self.stdout, rel)
    }

    fn finish(&mut self, root: &Path) -> io::Result<()> {
        drop(self.child.stdin.take());
        if !self.stdout.fill_buf()?.is_empty() || !matches!(self.child.wait()?.code(), Some(0 | 1))
        {
            return Err(unreadable().into());
        }
        if self.policy != Policy::read(root)? {
            return Err(io::Error::other("project ignore policy changed"));
        }
        for (path, observed) in &self.ancestors {
            if file_stamp(path)? != *observed {
                return Err(io::Error::other("project ignore policy changed"));
            }
        }
        Ok(())
    }
}

impl Drop for IgnoreProcess {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn ignore_answer(reader: &mut impl BufRead, rel: &str) -> io::Result<bool> {
    let source = ignore_field(reader)?;
    let line = ignore_field(reader)?;
    let pattern = ignore_field(reader)?;
    let path = ignore_field(reader)?;
    let unmatched = source.is_empty() && line.is_empty() && pattern.is_empty();
    let matched = !source.is_empty() && !line.is_empty() && line.iter().all(u8::is_ascii_digit);
    if path != rel.as_bytes() || !(unmatched || matched) {
        return Err(unreadable().into());
    }
    Ok(unmatched || pattern.starts_with(b"!"))
}

fn ignore_field(reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
    let mut field = Vec::new();
    reader.read_until(0, &mut field)?;
    if field.pop() != Some(0) {
        return Err(unreadable().into());
    }
    Ok(field)
}

fn git(root: &Path) -> Command {
    let mut command = crate::git_command::git();
    command
        .arg("-C")
        .arg(crate::repo::git_path(root).as_os_str())
        .arg("--no-optional-locks")
        .stdin(Stdio::null());
    command
}

fn git_output(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let Output { status, stdout, .. } = git(root).args(args).output()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "git {} exited with {status}",
            args[0]
        )));
    }
    Ok(stdout)
}

fn gitlinks(root: &Path) -> io::Result<HashSet<Vec<u8>>> {
    let output = git_output(root, &["ls-files", "--stage", "-z"])?;
    if output.is_empty() {
        return Ok(HashSet::new());
    }
    let records = output.strip_suffix(b"\0").ok_or_else(unreadable)?;
    let mut links = HashSet::new();
    for record in records.split(|b| *b == 0) {
        let (header, path) = record.split_at(
            record
                .iter()
                .position(|b| *b == b'\t')
                .ok_or_else(unreadable)?,
        );
        if !is_repo_relative(&path[1..]) {
            return Err(unreadable().into());
        }
        if header.starts_with(b"160000 ") {
            links.insert(path[1..].to_vec());
        }
    }
    Ok(links)
}

/// The checked-out submodules of `root`, one level deep.
pub(crate) fn submodules(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut roots = Vec::new();
    for link in gitlinks(root)? {
        let path = root.join(native_path(&link)?);
        if path.join(".git").exists() {
            roots.push(path);
        }
    }
    Ok(roots)
}

#[derive(PartialEq, Eq)]
struct Policy {
    config: Vec<u8>,
    files: BTreeMap<PathBuf, Option<FileStamp>>,
}

impl Policy {
    fn read(root: &Path) -> io::Result<Self> {
        let config = git_output(root, &["config", "--includes", "--null", "--list"])?;
        let paths = git_output(
            root,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "index",
                "--git-path",
                "info/exclude",
                "--shared-index-path",
            ],
        )?;
        let paths = paths.strip_suffix(b"\n").ok_or_else(unreadable)?;
        let paths: Vec<_> = paths.split(|b| *b == b'\n').collect();
        if !matches!(paths.len(), 2 | 3) || paths.iter().any(|path| path.is_empty()) {
            return Err(unreadable().into());
        }
        let mut files = BTreeMap::new();
        for path in paths {
            let path = root.join(native_path(path)?);
            files.insert(path.clone(), file_stamp(&path)?);
        }
        if let Some(path) = excludes_file(root)? {
            files.insert(path.clone(), file_stamp(&path)?);
        }
        Ok(Self { config, files })
    }
}

fn excludes_file(root: &Path) -> io::Result<Option<PathBuf>> {
    let output = git(root)
        .args([
            "config",
            "--includes",
            "--null",
            "--path",
            "--get",
            "core.excludesFile",
        ])
        .output()?;
    match output.status.code() {
        Some(0) => {
            let path = output.stdout.strip_suffix(b"\0").ok_or_else(unreadable)?;
            Ok(Some(root.join(native_path(path)?)))
        }
        Some(1) => Ok(std::env::var_os("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|value| !value.is_empty())
                    .map(PathBuf::from)
                    .or_else(std::env::home_dir)
                    .map(|home| home.join(".config"))
            })
            .map(|config| root.join(config).join("git").join("ignore"))),
        _ => Err(unreadable().into()),
    }
}

fn native_path(bytes: &[u8]) -> io::Result<PathBuf> {
    if bytes.contains(&0) {
        return Err(unreadable().into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        Ok(PathBuf::from(
            std::str::from_utf8(bytes).map_err(|_| unreadable())?,
        ))
    }
}

#[derive(PartialEq, Eq)]
struct FileStamp {
    size: u64,
    modified: std::time::SystemTime,
    readonly: bool,
    #[cfg(unix)]
    unix: (u64, u64, i64, i64),
    #[cfg(not(unix))]
    bytes: Option<Vec<u8>>,
}

fn file_stamp(path: &Path) -> io::Result<Option<FileStamp>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    Ok(Some(FileStamp {
        size: metadata.len(),
        modified: metadata.modified()?,
        readonly: metadata.permissions().readonly(),
        #[cfg(unix)]
        unix: (
            metadata.dev(),
            metadata.ino(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ),
        #[cfg(not(unix))]
        bytes: metadata.is_file().then(|| fs::read(path)).transpose()?,
    }))
}

// The scope's own pathspecs, plus the ancestor pathspecs the `.csproj` and
// `Directory.Build.props` scan reads through.
fn query_pathspecs(scope: &[String]) -> Vec<String> {
    let mut specs = crate::freshness::status::scope_pathspecs(scope);
    specs.extend(crate::freshness::relevance::config_pathspecs(scope));
    specs
}

// A record Git could have written: a relative path whose every component is a
// real name. An absolute path, or an empty, `.` or `..` component, is not one.
fn is_repo_relative(rel: &[u8]) -> bool {
    !rel.is_empty()
        && !rel.starts_with(b"/")
        && rel
            .split(|b| *b == b'/')
            .all(|part| !part.is_empty() && part != b"." && part != b"..")
}

// Git's own text names the cause and, for a folder of another owner, the
// command that admits it, so it follows the status. Git prints a line break in a
// path as it is, and the path can be of any file that Git reads. A line break of
// the text and one of a path look the same, so the whole text is one line.
fn refusal(output: &Output) -> String {
    let status = format!("git exited with {}", output.status);
    let text = String::from_utf8_lossy(&output.stderr);
    match crate::printable::inline(text.trim()) {
        text if text.is_empty() => status,
        text => format!("{status}\n  {text}"),
    }
}

fn unreadable() -> IgnoreQueryError {
    IgnoreQueryError("unreadable output".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn first_use_ac_8_no_control_character_of_git_is_printed() {
        use std::os::unix::process::ExitStatusExt;

        let refused = |stderr: &str| {
            refusal(&Output {
                status: std::process::ExitStatus::from_raw(128 << 8),
                stdout: Vec::new(),
                stderr: stderr.as_bytes().to_vec(),
            })
        };
        let status = "git exited with exit status: 128";
        assert_eq!(
            refused("fatal: in file a\nnext: x\r\n\tgit \u{1b}[2J\u{2028}b\n"),
            format!("{status}\n  fatal: in file a\\nnext: x\\r\\n\\tgit \\x1b[2J\\u{{2028}}b")
        );
        assert_eq!(refused(" \n"), status);
    }

    fn parse(records: &[&str]) -> Result<Ignored, IgnoreQueryError> {
        let mut bytes = Vec::new();
        for r in records {
            bytes.extend_from_slice(r.as_bytes());
            bytes.push(0);
        }
        Ignored::parse(&bytes)
    }

    fn scope(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn a_trailing_nul_leaves_no_empty_record_and_no_output_is_the_empty_set() {
        crate::test_process::run_test(None, || {
            let set = parse(&["build/", "lib/slug.js"]).unwrap();
            assert_eq!(set.dirs.len(), 1);
            assert_eq!(set.files.len(), 1);
            assert!(Ignored::parse(b"").unwrap().is_empty());
        })
    }

    #[test]
    fn an_empty_interior_record_is_unreadable() {
        crate::test_process::run_test(None, || {
            let mut bytes = b"build/\0".to_vec();
            bytes.extend_from_slice(b"\0out/\0");
            assert_eq!(Ignored::parse(&bytes), Err(unreadable()));
        })
    }

    #[test]
    fn an_answer_whose_last_record_is_unterminated_is_unreadable() {
        crate::test_process::run_test(None, || {
            assert_eq!(Ignored::parse(b"build/"), Err(unreadable()));
            assert_eq!(Ignored::parse(b"build/\0out/"), Err(unreadable()));
            assert_eq!(Ignored::parse(b"\0"), Err(unreadable()));
        })
    }

    #[test]
    fn escaping_records_are_unreadable() {
        crate::test_process::run_test(None, || {
            for bad in ["/etc/passwd", "..", "a/../b", "a//b", "./a"] {
                assert_eq!(
                    Ignored::parse(format!("{bad}\0").as_bytes()),
                    Err(unreadable()),
                    "{bad} must not parse"
                );
            }
        })
    }

    #[test]
    fn non_utf8_paths_ac_1_ignore_records_preserve_bytes() {
        crate::test_process::run_test(None, || {
            let set = Ignored::parse(b"src/\xff.ts\0gen/\xfe/\0").unwrap();
            assert!(set.covers_bytes(b"src/\xff.ts"));
            assert!(!set.covers_bytes(b"src/\xfe.ts"));
            assert!(!set.covers_bytes("src/�.ts".as_bytes()));
            assert!(set.covers_bytes(b"gen/\xfe/deep/a.ts"));
            assert!(!set.covers_bytes(b"gen/\xff/deep/a.ts"));
            for bad in [
                b"a/../\xff\0".as_slice(),
                b"a//\xff\0",
                b"/\xff\0",
                b"\xff\0\0",
                b"\xff",
            ] {
                assert_eq!(Ignored::parse(bad), Err(unreadable()));
            }
        })
    }

    #[test]
    fn covers_respects_component_boundaries_and_directory_ancestors() {
        crate::test_process::run_test(None, || {
            let set = parse(&["build/", "lib/slug.js", "gen/deep/"]).unwrap();
            assert!(set.covers("build"));
            assert!(set.covers("build/slug.mjs"));
            assert!(set.covers("lib/slug.js"));
            assert!(set.covers("gen/deep/anything/x.ts"));
            assert!(
                !set.covers("buildx/a.ts"),
                "a name prefix is not a component"
            );
            assert!(!set.covers("lib/keep.ts"), "a file record covers one path");
            assert!(!set.covers("gen/other/x.ts"));
        })
    }

    #[test]
    fn a_root_without_a_git_entry_is_the_empty_set_and_runs_no_git() {
        crate::test_process::run_test(None, || {
            let dir = crate::test_process::fresh_dir("scout-walk-ignored");
            let set = Ignored::for_scope(&dir, &scope(&["."])).unwrap();
            assert!(set.is_empty());
            assert!(!set.covers("build/slug.mjs"));
        })
    }

    #[test]
    fn a_nonempty_set_removes_exactly_its_paths_and_keeps_the_walk_order() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("scout-walk-ignored-order");
            for (rel, body) in [
                ("src/a.ts", "a"),
                ("src/z.ts", "z"),
                ("src/build/keep.ts", "k"),
                ("build/slug.mjs", "b"),
                ("build/sub/deep.ts", "d"),
            ] {
                let path = root.join(rel);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, body).unwrap();
            }

            let set = parse(&["build/", "lib/slug.js"]).unwrap();
            let files = crate::walk::list_source_files(&root, &[".".to_string()], &set).unwrap();
            assert_eq!(
                files,
                vec![
                    "src/a.ts".to_string(),
                    "src/build/keep.ts".to_string(),
                    "src/z.ts".to_string(),
                ],
                "an ignored directory record drops its whole subtree, a name that \
             merely shares its prefix stays"
            );

            let nested =
                crate::walk::list_source_files(&root, &["build/sub".to_string()], &set).unwrap();
            assert!(
                nested.is_empty(),
                "a scope below an ignored ancestor is skipped whole: {nested:?}"
            );
        })
    }

    #[test]
    fn the_query_covers_the_scope_and_its_ancestor_configuration_paths() {
        crate::test_process::run_test(None, || {
            assert_eq!(query_pathspecs(&scope(&["."])), vec![".".to_string()]);
            let specs = query_pathspecs(&scope(&["a/b"]));
            assert!(specs.contains(&":(literal)a/b".to_string()));
            assert!(specs.contains(&":(literal)a/Directory.Build.props".to_string()));
            assert!(specs.contains(&":(glob)a/*.csproj".to_string()));
        })
    }
}
