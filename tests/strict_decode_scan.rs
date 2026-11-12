//! A whole-word scan keeps strict UTF-8 decodes out of the query and CLI
//! trees. A file that is not valid UTF-8 must answer with the lines it holds,
//! and a strict decode is what silently empties such an answer, so the one
//! place that still refuses it -- the `at` verb, by name -- is the only entry
//! the closed list carries.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

/// Every name a strict decode answers to.
const DECODE_NAMES: &[&str] = &[
    "from_utf8",
    "from_utf8_unchecked",
    "read_to_string",
    "read_line",
];

/// Fewer sources than this means the scan cannot see the tree it guards.
const MINIMUM_SOURCES: usize = 50;

/// One admitted use: its file, the decode name, the exact count and why it is
/// admitted.
struct AllowedDecode {
    file: &'static str,
    name: &'static str,
    count: usize,
    reason: &'static str,
}

const ALLOWED_DECODES: &[AllowedDecode] = &[AllowedDecode {
    file: "src/cli/at.rs",
    name: "from_utf8",
    count: 1,
    reason: "the `at` verb refuses a file that is not UTF-8, by name",
}];

fn tree_sources() -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    for directory in ["src/query", "src/cli"] {
        collect_sources(&root.join(directory), root, &mut sources);
    }
    for module_root in ["src/query.rs", "src/cli.rs"] {
        let path = root.join(module_root);
        sources.push((
            module_root.to_string(),
            fs::read(&path).expect("read a module root"),
        ));
    }
    sources.sort_by(|left, right| left.0.cmp(&right.0));
    sources
}

fn collect_sources(directory: &Path, root: &Path, sources: &mut Vec<(String, Vec<u8>)>) {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries {
        let entry = entry.expect("source entry");
        let path = entry.path();
        let file_type = entry.file_type().expect("source entry type");
        if file_type.is_dir() {
            collect_sources(&path, root, sources);
        } else if path.extension() == Some(OsStr::new("rs")) {
            let relative = path
                .strip_prefix(root)
                .expect("source path is under the root")
                .to_string_lossy()
                .replace('\\', "/");
            sources.push((relative, fs::read(&path).expect("read source file")));
        }
    }
}

/// The scanned trees a complete list entry has to sit in.
fn in_scanned_tree(file: &str) -> bool {
    file == "src/query.rs"
        || file == "src/cli.rs"
        || file.starts_with("src/query/")
        || file.starts_with("src/cli/")
}

fn is_word_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// True when the match at `at` stands alone: no word character touches it on
/// either side, so `from_utf8_lossy` is a different name and never matches.
fn whole_word(text: &str, at: usize, len: usize) -> bool {
    let before = text[..at].chars().next_back();
    let after = text[at + len..].chars().next();
    !matches!(before, Some(character) if is_word_character(character))
        && !matches!(after, Some(character) if is_word_character(character))
}

/// One admitted use, found in the scanned sources.
struct FoundDecode {
    file: String,
    line: usize,
    name: &'static str,
}

fn scan_sources(sources: &[(String, Vec<u8>)], allowed: &[AllowedDecode]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut complete_entries: Vec<&AllowedDecode> = Vec::new();

    for entry in allowed {
        let complete = in_scanned_tree(entry.file)
            && entry.file.ends_with(".rs")
            && DECODE_NAMES.contains(&entry.name)
            && entry.count >= 1
            && !entry.reason.trim().is_empty();
        if complete {
            complete_entries.push(entry);
        } else {
            problems.push(format!("{}: malformed entry", entry.file));
        }
    }

    if sources.len() < MINIMUM_SOURCES {
        problems.push(format!(
            "the scan read {} sources, fewer than {MINIMUM_SOURCES}",
            sources.len()
        ));
    }

    let mut found: Vec<FoundDecode> = Vec::new();
    for (file, bytes) in sources {
        let Ok(text) = std::str::from_utf8(bytes) else {
            problems.push(format!("{file}: source is not UTF-8"));
            continue;
        };
        for (index, line) in text.lines().enumerate() {
            for name in DECODE_NAMES {
                let mut from = 0;
                while let Some(offset) = line[from..].find(name) {
                    let at = from + offset;
                    from = at + name.len();
                    if whole_word(line, at, name.len()) {
                        found.push(FoundDecode {
                            file: file.clone(),
                            line: index + 1,
                            name,
                        });
                    }
                }
            }
        }
    }

    for entry in &complete_entries {
        let count = found
            .iter()
            .filter(|hit| hit.file == entry.file && hit.name == entry.name)
            .count();
        if count != entry.count {
            problems.push(format!(
                "{}: {} {} use(s), the closed list says {} ({})",
                entry.file, count, entry.name, entry.count, entry.reason
            ));
        }
    }

    for hit in &found {
        let listed = complete_entries
            .iter()
            .any(|entry| entry.file == hit.file && entry.name == hit.name);
        if !listed {
            problems.push(format!(
                "{}:{}: unlisted {} use",
                hit.file, hit.line, hit.name
            ));
        }
    }

    problems
}

/// A source set padded to the minimum size, so a synthetic case reports only
/// the refusal it builds.
fn padded(source: (&str, Vec<u8>)) -> Vec<(String, Vec<u8>)> {
    let mut sources = vec![(source.0.to_string(), source.1)];
    for index in 1..MINIMUM_SOURCES {
        sources.push((
            format!("src/query/filler-{index}.rs"),
            b"fn f() {}\n".to_vec(),
        ));
    }
    sources
}

#[test]
fn strict_decode_scan_ac_5_each_refusal_names_its_file() {
    crate::test_process::run_test(None, || {
        let unlisted = padded((
            "src/query/example.rs",
            b"fn f() {\n    let _ = read_to_string;\n}\n".to_vec(),
        ));
        let problems = scan_sources(&unlisted, &[]);
        assert_eq!(
            problems.len(),
            1,
            "an unlisted use is not refused: {problems:?}"
        );
        assert!(
            problems[0].contains("src/query/example.rs:2"),
            "the refusal names no file and line: {}",
            problems[0]
        );

        let wrong_count = padded((
            "src/query/example.rs",
            b"fn f() {\n    from_utf8(x);\n}\n".to_vec(),
        ));
        let too_many = [AllowedDecode {
            file: "src/query/example.rs",
            name: "from_utf8",
            count: 2,
            reason: "a synthetic entry",
        }];
        let problems = scan_sources(&wrong_count, &too_many);
        assert_eq!(
            problems.len(),
            1,
            "a wrong count is not refused: {problems:?}"
        );
        assert!(
            problems[0].contains("src/query/example.rs"),
            "the count refusal names no file: {}",
            problems[0]
        );

        let not_utf8 = padded(("src/query/example.rs", vec![0xff, 0xfe, b'\n']));
        let problems = scan_sources(&not_utf8, &[]);
        assert_eq!(
            problems.len(),
            1,
            "a source that is not UTF-8 is not refused: {problems:?}"
        );
        assert!(
            problems[0].contains("src/query/example.rs"),
            "the source refusal names no file: {}",
            problems[0]
        );

        let short = [("src/query/example.rs".to_string(), b"fn f() {}\n".to_vec())];
        let problems = scan_sources(&short, &[]);
        assert_eq!(
            problems.len(),
            1,
            "a short scan is not refused: {problems:?}"
        );
        assert!(
            problems[0].contains("fewer than"),
            "the short-scan refusal reads {problems:?}"
        );
    })
}

#[test]
fn strict_decode_scan_ac_5_the_lossy_reader_is_a_different_name() {
    crate::test_process::run_test(None, || {
        let lossy = padded((
            "src/query/example.rs",
            b"fn f() {\n    let _ = String::from_utf8_lossy;\n    let _ = from_utf16_lossy;\n}\n"
                .to_vec(),
        ));
        let problems = scan_sources(&lossy, &[]);
        assert!(
            problems.is_empty(),
            "a lossy decode is refused as if it were strict: {problems:?}"
        );
    })
}

#[test]
fn strict_decode_scan_ac_5_a_bad_list_entry_is_refused_once() {
    crate::test_process::run_test(None, || {
        let source = padded(("src/query/example.rs", b"fn f() {}\n".to_vec()));
        let entries = [
            AllowedDecode {
                file: "",
                name: "from_utf8",
                count: 1,
                reason: "no file",
            },
            AllowedDecode {
                file: "src/query/example.rs",
                name: "read_to_end",
                count: 1,
                reason: "no such name",
            },
            AllowedDecode {
                file: "src/query/example.rs",
                name: "from_utf8",
                count: 0,
                reason: "no count",
            },
            AllowedDecode {
                file: "src/query/example.rs",
                name: "from_utf8",
                count: 1,
                reason: " ",
            },
        ];
        let problems = scan_sources(&source, &entries);
        assert_eq!(
            problems.len(),
            4,
            "a bad entry is not refused once each: {problems:?}"
        );
        for problem in problems {
            assert!(
                problem.contains("malformed entry"),
                "the refusal reads {problem:?}"
            );
        }
    })
}

#[test]
fn strict_decode_scan_ac_5_the_tree_has_no_unlisted_strict_decode() {
    crate::test_process::run_test(None, || {
        let sources = tree_sources();
        assert!(
            sources.len() >= MINIMUM_SOURCES,
            "the scan read {} sources",
            sources.len()
        );
        let problems = scan_sources(&sources, ALLOWED_DECODES);
        assert!(
            problems.is_empty(),
            "the tree holds a strict decode outside the closed list:\n{}",
            problems.join("\n")
        );
    })
}

mod test_process;
