// The `at` verb: the declarations whose span holds one line of a file.
//
// The answer is parsed from the bytes on disk at query time, so this arm reads
// no graph, opens no validation and prints no freshness line. It cannot touch
// the index, log telemetry or write a `.scout` entry, and it needs no `map`.

use std::fs;
use std::path::Path;

use crate::enclosing;
use crate::exit::{EXIT_FAILURE, EXIT_NO_RESULT, EXIT_OK, EXIT_USAGE};
use crate::experimental::{self, Switch};
use crate::extract::depth;
use crate::printable::inline;
use crate::query::json::J;
use crate::usage::AT_USAGE;

use super::root::require_repo;

const OFF: &str = "error: `at` is Experimental; set SCOUT_EXPERIMENTAL=at to turn it on";

/// One `<file>:<line>` position, split at the last colon so a Windows drive
/// letter or a colon inside a directory name cannot split it.
struct Position {
    path: String,
    line: u32,
}

/// Runs `at` and answers its exit code, stdout and an optional stderr note.
pub(crate) fn cmd_at(cwd: &Path, args: &[String]) -> (i32, String, Option<String>) {
    let switch = Switch::parse(std::env::var_os(experimental::VARIABLE).as_deref());
    if switch == Switch::Malformed {
        return (EXIT_FAILURE, experimental::MALFORMED.to_string(), None);
    }
    if !switch.allows("at") {
        return (EXIT_FAILURE, OFF.to_string(), None);
    }
    let Some((json, position)) = request(args) else {
        return (EXIT_USAGE, AT_USAGE.to_string(), None);
    };
    let root = match require_repo(cwd) {
        Ok(root) => root,
        Err(reason) => return refuse(reason),
    };
    let abs = crate::repo::resolve_from(cwd, Path::new(&position.path));
    let Some(rel) = relative(&abs, &root) else {
        return refuse(format!("{} is outside the repository", position.path));
    };
    match read_file(&abs, &rel, &position) {
        Ok(text) => answer(&rel, &text, &position, json),
        Err(reason) => refuse(reason),
    }
}

fn request(args: &[String]) -> Option<(bool, Position)> {
    let mut json = false;
    let mut positions: Vec<&str> = Vec::new();
    for arg in args {
        if arg == "--json" {
            json = true;
        } else {
            positions.push(arg);
        }
    }
    match positions.as_slice() {
        [position] => Some((json, Position::parse(position)?)),
        _ => None,
    }
}

impl Position {
    fn parse(arg: &str) -> Option<Position> {
        let (path, line) = arg.rsplit_once(':')?;
        if path.is_empty() || !is_line(line) {
            return None;
        }
        Some(Position {
            path: path.to_string(),
            line: line.parse().ok()?,
        })
    }
}

// A line number is decimal, unsigned and carries no leading zero, and it must
// fit the type the answer reports; every other spelling is the same refusal.
fn is_line(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii_digit() && first != '0' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_digit())
}

// The file checks, in the order the answer promises them: outside the
// repository, missing, not a regular file, an unsupported extension, not
// UTF-8, a line past the last one.
fn read_file(abs: &Path, rel: &str, position: &Position) -> Result<String, String> {
    let typed = &position.path;
    if !abs.exists() {
        return Err(format!("{typed}: no such file"));
    }
    if !abs.is_file() {
        return Err(format!("{typed}: not a regular file"));
    }
    if !enclosing::is_supported(rel) {
        return Err(format!("{typed}: unsupported file extension"));
    }
    let bytes = fs::read(abs).map_err(|error| format!("{typed}: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{typed}: not UTF-8"))?;
    let lines = line_count(&text);
    if position.line as usize > lines {
        return Err(format!(
            "{typed}: line {} is past the last line ({lines})",
            position.line
        ));
    }
    Ok(text)
}

// Lines count by `\n`, so a trailing newline adds no line and a file that does
// not end with one still has its last line.
fn line_count(text: &str) -> usize {
    let newlines = text.matches('\n').count();
    if text.is_empty() || text.ends_with('\n') {
        newlines
    } else {
        newlines + 1
    }
}

// The repository-relative spelling of `abs`, or `None` when it lies outside
// the repository. The lexical test settles the ordinary case; the canonical
// test settles a root the process reached through a symbolic link, where two
// spellings name one directory. The file's own last component is never
// resolved, so a link that leaves the repository cannot become an answer.
fn relative(abs: &Path, root: &Path) -> Option<String> {
    if let Ok(rest) = abs.strip_prefix(root) {
        if !rest.as_os_str().is_empty() {
            return Some(slash(rest));
        }
    }
    let canonical_root = root.canonicalize().ok()?;
    let canonical_parent = abs.parent()?.canonicalize().ok()?;
    let rest = canonical_parent.strip_prefix(&canonical_root).ok()?;
    let joined = rest.join(abs.file_name()?);
    (!joined.as_os_str().is_empty()).then(|| slash(&joined))
}

fn slash(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn answer(rel: &str, text: &str, position: &Position, json: bool) -> (i32, String, Option<String>) {
    if crate::parse::is_csharp(rel) {
        if let Err(too_deep) = depth::check_source(text) {
            return refuse(format!("{}: {too_deep}", position.path));
        }
    }
    let answer = match depth::on_large_stack(|| enclosing::enclosing(rel, text, position.line)) {
        Ok(Some(answer)) => answer,
        Ok(None) => return refuse(format!("{}: unsupported file extension", position.path)),
        Err(error) => return refuse(format!("{}: {error}", position.path)),
    };
    let (code, outcome) = if answer.rows.is_empty() {
        (EXIT_NO_RESULT, "zero-hit")
    } else {
        (EXIT_OK, "hit")
    };
    if json {
        return (
            code,
            json_answer(rel, position.line, &answer, outcome),
            None,
        );
    }
    let (out, note) = text_answer(rel, position.line, &answer);
    (code, out, note)
}

/// The rows and the syntax-error note of one text answer.
pub(super) fn text_answer(
    rel: &str,
    line: u32,
    answer: &enclosing::Answer,
) -> (String, Option<String>) {
    let rel = inline(rel);
    let out = if answer.rows.is_empty() {
        format!("no declaration encloses {rel}:{line}")
    } else {
        answer
            .rows
            .iter()
            .map(|row| {
                format!(
                    "{rel}:{}-{} {} {}",
                    row.start_line,
                    row.end_line,
                    row.kind,
                    inline(&row.name)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let note = answer.parse_errors.then(|| {
        format!("note: {rel} has a syntax error, and the spans come from the recovered parse tree")
    });
    (out, note)
}

fn json_answer(rel: &str, line: u32, answer: &enclosing::Answer, outcome: &str) -> String {
    let chain = answer
        .rows
        .iter()
        .map(|row| {
            J::Obj(vec![
                ("kind", J::Str(row.kind.to_string())),
                ("name", J::Str(row.name.clone())),
                ("startLine", J::UInt(row.start_line as u64)),
                ("endLine", J::UInt(row.end_line as u64)),
                ("depth", J::UInt(row.depth as u64)),
            ])
        })
        .collect();
    J::Obj(vec![
        ("schema_version", J::UInt(1)),
        ("file", J::Str(rel.to_string())),
        ("line", J::UInt(line as u64)),
        ("chain", J::Arr(chain)),
        ("parseErrors", J::Bool(answer.parse_errors)),
        ("outcome", J::Str(outcome.to_string())),
    ])
    .to_json_string()
}

pub(super) fn refuse(reason: String) -> (i32, String, Option<String>) {
    (EXIT_FAILURE, format!("error: {}", inline(&reason)), None)
}
