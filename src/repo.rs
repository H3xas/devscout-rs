// scout-root/repo-root discovery, git common dir, worktree resolution, plus
// registry read.
//
// `git_dir_for`/`git_common_dir` deliberately read `.git`'s type and contents
// with single syscalls rather than a separate existence check followed by a
// read; a TOCTOU race that would otherwise surface as an error simply yields
// `None` here ("safer, not narrower").

use std::borrow::Cow;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

// ---------------------------------------------------------------------------
// Path resolution helpers -- lexical only, never touching symlinks (distinct
// from `fs::canonicalize`): resolve, dirname, and `.`/`..` normalization.
// ---------------------------------------------------------------------------

// Makes `path` absolute against the process cwd when relative, then lexically
// normalizes (`.`/`..` collapsed, no symlink resolution, cannot climb above the
// root). The result may name a path that does not exist; nothing here touches
// disk beyond `current_dir()`.
pub(crate) fn resolve_path(path: &Path) -> PathBuf {
    let base = if path.is_absolute() {
        path.to_path_buf()
    } else {
        // An unavailable cwd is effectively unreachable in practice, so this
        // falls back to `/` rather than propagating a nonexistent failure mode
        // into every caller's signature.
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    };
    normalize(&base)
}

// Lexical `.`/`..` collapse on an already-absolute input: a `..` that would
// climb above the root is a no-op (there is no path above `/`), which is what
// makes `resolve_path` a real resolve instead of a mere concatenation.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
                // else: already at the root (or empty) -- no-op, clamping at
                // the root.
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves `path` against `base`: `path` alone when it is absolute, otherwise
/// `path` joined onto `base`; lexically normalized either way, with no symlink
/// resolution and no requirement that the result exist. `base` is expected
/// absolute (callers pass a process cwd or an already-resolved directory),
/// which is what lets this skip prefixing the cwd.
pub fn resolve_from(base: &Path, path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    normalize(&joined)
}

/// Git for Windows needs ordinary drive paths. UNC and device paths keep their native spelling.
pub fn git_path(path: &Path) -> Cow<'_, Path> {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        use std::path::Prefix;

        let ordinary = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::VerbatimDisk(_) => &text[4..],
                Prefix::Disk(_) => text,
                _ => return Cow::Borrowed(path),
            },
            _ => text,
        };
        return if ordinary.contains('\\') {
            Cow::Owned(PathBuf::from(ordinary.replace('\\', "/")))
        } else {
            Cow::Borrowed(Path::new(ordinary))
        };
    }
    Cow::Borrowed(path)
}

// Parent directory with a fixed point at the root (`dirname("/") == "/"`),
// unlike `Path::parent()` which returns `None` there. Preserving that fixed
// point is what lets `climb`'s loop-termination check (`parent == current`)
// terminate cleanly.
fn dirname(p: &Path) -> PathBuf {
    p.parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| p.to_path_buf())
}

// ---------------------------------------------------------------------------
// Root discovery
// ---------------------------------------------------------------------------

// Walks `dir` and its ancestors for an entry literally named `marker`
// (existence does not distinguish file vs. directory, so a worktree's `.git`
// FILE matches exactly like a normal repo's `.git` DIRECTORY). Returns the
// first ancestor that has one, or `None` once the search reaches the filesystem
// root without a match.
fn climb(dir: &Path, marker: &str) -> Option<PathBuf> {
    let mut current = dir.to_path_buf();
    loop {
        match fs::symlink_metadata(current.join(marker)) {
            Ok(_) => return Some(current),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Some(current),
        }
        let parent = dirname(&current);
        if parent == current {
            return None;
        }
        current = parent;
    }
}

// Resolves `start_path` to an absolute path, then uses that path's containing
// directory unless the path itself is already a directory. A path that does not
// exist is treated the same as "not a directory": its dirname. `fs::metadata`
// follows symlinks (not `symlink_metadata`).
fn start_dir(start_path: &Path) -> PathBuf {
    let abs = resolve_path(start_path);
    match fs::metadata(&abs) {
        Ok(meta) if meta.is_dir() => abs,
        _ => dirname(&abs),
    }
}

/// Nearest ancestor of `start_path` containing a `.scout` entry, or `None`.
pub fn find_scout_root(start_path: &Path) -> Option<PathBuf> {
    climb(&start_dir(start_path), crate::layout::FALLBACK_DIR)
}

/// Nearest ancestor of `start_path` containing a `.git` entry, or `None`. This
/// matches on *any* `.git` entry regardless of type. Inside a linked worktree,
/// `<worktree>/.git` is a FILE (see `git_dir_for`), so this returns the
/// worktree's own directory, not the main repo root -- resolving through to the
/// shared root is `git_common_dir`'s job, not this one's.
pub fn find_repo_root(start_path: &Path) -> Option<PathBuf> {
    climb(&start_dir(start_path), ".git")
}

/// Selects the initialized root, allowing a nearer worktree of the same Git repository.
pub fn resolve_root(start_path: &Path) -> Option<PathBuf> {
    let scout = find_scout_root(start_path);
    let git = find_repo_root(start_path);
    if let (Some(initialized), Some(worktree)) = (&scout, &git) {
        if worktree != initialized && worktree.starts_with(initialized) {
            let outer_common = find_repo_root(initialized).and_then(|r| git_common_dir(&r));
            if let (Some(outer), Some(inner)) = (outer_common, git_common_dir(worktree)) {
                if outer == inner && inner.is_dir() {
                    return git;
                }
            }
        }
    }
    scout.or(git)
}

/// The `.scout` directory for a repo at `root` -- `root.join(".scout")`. Never fails.
pub fn scout_dir(root: &Path) -> PathBuf {
    root.join(crate::layout::FALLBACK_DIR)
}

/// Repo-relative path: resolves both paths, slices `abs_path` from
/// `resolve(root).len() + 1`, and rejoins on `/`. No containment check: if
/// `abs_path` is not actually nested under `root`, the result is whatever that
/// slice produces (unhardened, unspecified). `.get()` (not raw indexing) is
/// used only to avoid a UTF-8 char-boundary panic on that not-nested case; a
/// well-formed call (`abs_path` under `root`) always slices at the ASCII
/// separator byte, and an out-of-range start yields `""`.
pub fn rel_path(root: &Path, abs_path: &Path) -> String {
    let root_s = resolve_path(root).to_string_lossy().into_owned();
    let abs_s = resolve_path(abs_path).to_string_lossy().into_owned();
    let start = root_s.len() + 1;
    let sliced = abs_s.get(start..).unwrap_or("");
    sliced
        .split(std::path::MAIN_SEPARATOR)
        .collect::<Vec<_>>()
        .join("/")
}

// ---------------------------------------------------------------------------
// Git dir resolution -- pure filesystem parsing. Nothing here shells out to
// `git`; `git_dir_for`/`git_common_dir` read `.git`'s type and contents
// directly. The one `git rev-parse` shell-out in this crate lives in
// manifest.rs, not here.
// ---------------------------------------------------------------------------

/// The git dir for a checkout at `root`: a plain directory `<root>/.git` for a
/// normal repo, or the `gitdir:` pointer parsed out of `<root>/.git` when it is
/// a FILE (linked worktree). `None` when `<root>/.git` does not exist at all, or
/// when a FILE exists but has no parseable `gitdir:` line / an empty target.
pub fn git_dir_for(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    let meta = fs::metadata(&dot_git).ok()?;
    if meta.is_dir() {
        return Some(resolve_path(&dot_git));
    }
    let contents = fs::read_to_string(&dot_git).ok()?;
    let line = contents
        .split('\n')
        .find(|l| l.trim().starts_with("gitdir:"))?;
    let target = line.trim()["gitdir:".len()..].trim();
    if target.is_empty() {
        return None;
    }
    Some(resolve_path(&root.join(target)))
}

/// The SHARED git dir every worktree of the repo has in common:
/// `git_dir_for(root)` unless that dir carries a `commondir` file (linked
/// worktree), in which case the file's contents (trimmed) are resolved relative
/// to the git dir. `None` when `root` has no git dir at all (delegates to
/// `git_dir_for`).
pub fn git_common_dir(root: &Path) -> Option<PathBuf> {
    let git_dir = git_dir_for(root)?;
    let common_file = git_dir.join("commondir");
    let common = if common_file.exists() {
        let target = fs::read_to_string(&common_file).ok()?;
        resolve_path(&git_dir.join(target.trim()))
    } else {
        git_dir
    };
    Some(git_path(&common).into_owned())
}

// ---------------------------------------------------------------------------
// Minimal JSON reader -- dependency-free, sufficient for the registry's fixed,
// small schema and not a general-purpose substitute for a real JSON crate (no
// streaming, no arbitrary-precision numbers). Only `Object`/`Array`/`String`
// are consumed by the registry reader today -- `Bool`/`Number`/`Null` exist
// for a JSON parser to be a JSON parser, not because a registry field needs
// them.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
mod json {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Value>),
        Object(Vec<(String, Value)>),
    }

    pub fn parse(input: &str) -> Result<Value, String> {
        let chars: Vec<char> = input.chars().collect();
        let mut pos = 0usize;
        skip_ws(&chars, &mut pos);
        let value = parse_value(&chars, &mut pos)?;
        skip_ws(&chars, &mut pos);
        if pos != chars.len() {
            return Err(format!("unexpected trailing data at position {pos}"));
        }
        Ok(value)
    }

    fn skip_ws(chars: &[char], pos: &mut usize) {
        while matches!(chars.get(*pos), Some(' ' | '\t' | '\n' | '\r')) {
            *pos += 1;
        }
    }

    fn peek(chars: &[char], pos: usize) -> Result<char, String> {
        chars
            .get(pos)
            .copied()
            .ok_or_else(|| "unexpected end of input".to_string())
    }

    fn parse_value(chars: &[char], pos: &mut usize) -> Result<Value, String> {
        skip_ws(chars, pos);
        match peek(chars, *pos)? {
            '{' => parse_object(chars, pos),
            '[' => parse_array(chars, pos),
            '"' => parse_string(chars, pos).map(Value::String),
            't' => parse_literal(chars, pos, "true", Value::Bool(true)),
            'f' => parse_literal(chars, pos, "false", Value::Bool(false)),
            'n' => parse_literal(chars, pos, "null", Value::Null),
            c if c == '-' || c.is_ascii_digit() => parse_number(chars, pos),
            c => Err(format!("unexpected character '{c}' at {}", *pos)),
        }
    }

    fn parse_literal(
        chars: &[char],
        pos: &mut usize,
        lit: &str,
        value: Value,
    ) -> Result<Value, String> {
        for expected in lit.chars() {
            let c = peek(chars, *pos)?;
            if c != expected {
                return Err(format!("expected literal '{lit}' at {}", *pos));
            }
            *pos += 1;
        }
        Ok(value)
    }

    fn parse_object(chars: &[char], pos: &mut usize) -> Result<Value, String> {
        *pos += 1; // consume '{'
        let mut entries = Vec::new();
        skip_ws(chars, pos);
        if peek(chars, *pos)? == '}' {
            *pos += 1;
            return Ok(Value::Object(entries));
        }
        loop {
            skip_ws(chars, pos);
            if peek(chars, *pos)? != '"' {
                return Err(format!("expected string key at {}", *pos));
            }
            let key = parse_string(chars, pos)?;
            skip_ws(chars, pos);
            if peek(chars, *pos)? != ':' {
                return Err(format!("expected ':' at {}", *pos));
            }
            *pos += 1;
            let value = parse_value(chars, pos)?;
            entries.push((key, value));
            skip_ws(chars, pos);
            match peek(chars, *pos)? {
                ',' => *pos += 1,
                '}' => {
                    *pos += 1;
                    break;
                }
                c => return Err(format!("expected ',' or '}}' at {} (got '{c}')", *pos)),
            }
        }
        Ok(Value::Object(entries))
    }

    fn parse_array(chars: &[char], pos: &mut usize) -> Result<Value, String> {
        *pos += 1; // consume '['
        let mut items = Vec::new();
        skip_ws(chars, pos);
        if peek(chars, *pos)? == ']' {
            *pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            let value = parse_value(chars, pos)?;
            items.push(value);
            skip_ws(chars, pos);
            match peek(chars, *pos)? {
                ',' => *pos += 1,
                ']' => {
                    *pos += 1;
                    break;
                }
                c => return Err(format!("expected ',' or ']' at {} (got '{c}')", *pos)),
            }
        }
        Ok(Value::Array(items))
    }

    fn parse_string(chars: &[char], pos: &mut usize) -> Result<String, String> {
        *pos += 1; // consume opening quote
        let mut out = String::new();
        loop {
            let c = peek(chars, *pos)?;
            *pos += 1;
            match c {
                '"' => break,
                '\\' => {
                    let esc = peek(chars, *pos)?;
                    *pos += 1;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let cp = parse_hex4(chars, pos)?;
                            if (0xD800..=0xDBFF).contains(&cp) {
                                if peek(chars, *pos)? == '\\' && chars.get(*pos + 1) == Some(&'u') {
                                    *pos += 2;
                                    let low = parse_hex4(chars, pos)?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let c32 = 0x10000 + ((cp - 0xD800) << 10) + (low - 0xDC00);
                                        out.push(
                                            char::from_u32(c32).ok_or("invalid surrogate pair")?,
                                        );
                                    } else {
                                        return Err("invalid low surrogate".to_string());
                                    }
                                } else {
                                    return Err("unpaired high surrogate".to_string());
                                }
                            } else {
                                out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                            }
                        }
                        other => return Err(format!("invalid escape '\\{other}'")),
                    }
                }
                c if (c as u32) < 0x20 => return Err("control character in string".to_string()),
                c => out.push(c),
            }
        }
        Ok(out)
    }

    fn parse_hex4(chars: &[char], pos: &mut usize) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let c = peek(chars, *pos)?;
            let digit = c
                .to_digit(16)
                .ok_or_else(|| format!("invalid hex digit '{c}'"))?;
            value = value * 16 + digit;
            *pos += 1;
        }
        Ok(value)
    }

    fn parse_number(chars: &[char], pos: &mut usize) -> Result<Value, String> {
        let start = *pos;
        if peek(chars, *pos)? == '-' {
            *pos += 1;
        }
        while matches!(chars.get(*pos), Some(c) if c.is_ascii_digit()) {
            *pos += 1;
        }
        if matches!(chars.get(*pos), Some('.')) {
            *pos += 1;
            while matches!(chars.get(*pos), Some(c) if c.is_ascii_digit()) {
                *pos += 1;
            }
        }
        if matches!(chars.get(*pos), Some('e' | 'E')) {
            *pos += 1;
            if matches!(chars.get(*pos), Some('+' | '-')) {
                *pos += 1;
            }
            while matches!(chars.get(*pos), Some(c) if c.is_ascii_digit()) {
                *pos += 1;
            }
        }
        let text: String = chars[start..*pos].iter().collect();
        text.parse::<f64>()
            .map(Value::Number)
            .map_err(|e| format!("invalid number '{text}': {e}"))
    }
}

// ---------------------------------------------------------------------------
// Registry read path. The write side (registering roots, writing the registry,
// listing, pruning dead entries) is not implemented here.
// ---------------------------------------------------------------------------

/// One entry from the registry's `roots` array. The registry stores entries
/// with no shape validation on read, so a missing key is not an error: this
/// defaults a missing or wrong-typed field to its zero value rather than
/// rejecting the whole registry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegistryEntry {
    /// The root value.
    pub root: String,
    /// The kind value.
    pub kind: String,
    /// The label value.
    pub label: Option<String>,
    /// The scope value.
    pub scope: Vec<String>,
    /// The initialized value.
    pub initialized: String,
    /// The last seen value.
    pub last_seen: String,
}

/// The parsed registry. Only the `roots` array is carried: the registry file
/// only ever holds `{roots}`, and no read-side API uses any other top-level
/// field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Registry {
    /// The roots value.
    pub roots: Vec<RegistryEntry>,
}

/// The two ways reading the registry can fail, both reported as `registry at
/// <path> ...`.
#[derive(Debug)]
pub enum RegistryError {
    /// The registry file could not be read or is not valid JSON. Read failures
    /// (permission, or the file vanishing in a race after the existence check)
    /// are reported here too, not as a separate IO variant.
    NotValidJson {
        /// The registry path.
        path: PathBuf,
        /// The read or parsing error text.
        detail: String,
    },
    /// The parsed value is not an object, or its `roots` field is not an array.
    NoRootsArray {
        /// The registry path.
        path: PathBuf,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::NotValidJson { path, detail } => {
                write!(
                    f,
                    "registry at {} is not valid JSON: {}",
                    crate::printable::path(path),
                    crate::printable::inline(detail)
                )
            }
            RegistryError::NoRootsArray { path } => {
                write!(
                    f,
                    "registry at {} has no \"roots\" array",
                    crate::printable::path(path)
                )
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// The registry file path: the `SCOUT_REGISTRY` env var when set, otherwise
/// `default_registry_path()`. Only an entirely *unset* var falls back; an
/// explicitly empty value is used verbatim.
///
/// There is no reliable way to derive an install root from wherever this binary
/// lives at runtime, so `default_registry_path` uses a runtime substitute (see
/// its doc comment). Every caller that cares about determinism already sets
/// `SCOUT_REGISTRY` explicitly, as this module's own tests do.
pub fn registry_path() -> PathBuf {
    match env::var("SCOUT_REGISTRY") {
        Ok(v) => PathBuf::from(v),
        Err(_) => default_registry_path(),
    }
}

/// The folder that holds the agent directory: `HOME` when it is set, otherwise
/// the user profile on Windows. PowerShell and `cmd` set no `HOME`, while Git
/// Bash sets it to the profile, so every shell there reaches the same files.
pub(crate) fn home_dir() -> Option<PathBuf> {
    env::var("HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| cfg!(windows).then(env::home_dir).flatten())
}

// Derived from `home_dir` -- the same test seam `initcmd.rs`'s
// `settings_path` establishes -- joined with `.claude/scout/repos.json`, the
// conventional install location for this tool. This assumes the tool is
// installed at `~/.claude/scout`; an install elsewhere (e.g. `cargo install`
// dropping the binary in `~/.cargo/bin` with no `~/.claude/scout` beside it)
// will not find a registry there.
//
// A missing home is not a hard error here the way it is in `settings_path` (a
// write path): this is read-only and `read_registry` already treats a
// missing/unreadable file as an empty registry, so an unresolvable path
// degrades gracefully to a bare relative `repos.json` (cwd-relative).
fn default_registry_path() -> PathBuf {
    match home_dir() {
        Some(home) => home
            .join(crate::layout::AGENT_DIR)
            .join(crate::layout::SCOUT_DIR)
            .join(crate::layout::REGISTRY_FILE),
        None => PathBuf::from(crate::layout::REGISTRY_FILE),
    }
}

/// Reads the registry. A missing file reads as an empty registry, not an error
/// (absence and corruption are deliberately distinguished: silently losing
/// every configured scope would look exactly like a repo that never had one).
/// A present-but-corrupt file returns `Err(RegistryError)`.
pub fn read_registry() -> Result<Registry, RegistryError> {
    let path = registry_path();
    if !path.exists() {
        return Ok(Registry::default());
    }
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            return Err(RegistryError::NotValidJson {
                path,
                detail: e.to_string(),
            })
        }
    };
    let value = json::parse(&text).map_err(|detail| RegistryError::NotValidJson {
        path: path.clone(),
        detail,
    })?;
    let roots_value = match &value {
        json::Value::Object(fields) => fields.iter().find(|(k, _)| k == "roots").map(|(_, v)| v),
        _ => None,
    };
    match roots_value {
        Some(json::Value::Array(items)) => Ok(Registry {
            roots: items.iter().map(entry_from_json).collect(),
        }),
        _ => Err(RegistryError::NoRootsArray { path }),
    }
}

/// The registered entry for `root` (resolved to absolute first), or `Ok(None)`
/// if none is registered. Returns `Err(RegistryError)` if the registry itself
/// is corrupt (propagated straight from `read_registry`).
pub fn entry_for(root: &Path) -> Result<Option<RegistryEntry>, RegistryError> {
    let abs = resolve_path(root).to_string_lossy().into_owned();
    let registry = read_registry()?;
    Ok(registry.roots.into_iter().find(|entry| entry.root == abs))
}

fn entry_from_json(value: &json::Value) -> RegistryEntry {
    let fields: &[(String, json::Value)] = match value {
        json::Value::Object(f) => f.as_slice(),
        _ => &[],
    };
    let find = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let as_string = |v: Option<&json::Value>| match v {
        Some(json::Value::String(s)) => Some(s.clone()),
        _ => None,
    };
    let scope = match find("scope") {
        Some(json::Value::Array(items)) => items
            .iter()
            .filter_map(|v| match v {
                json::Value::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    RegistryEntry {
        root: as_string(find("root")).unwrap_or_default(),
        kind: as_string(find("kind")).unwrap_or_default(),
        label: as_string(find("label")),
        scope,
        initialized: as_string(find("initialized")).unwrap_or_default(),
        last_seen: as_string(find("last_seen")).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;
