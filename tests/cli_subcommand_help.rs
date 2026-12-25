//! The shared argument scan, checked through the compiled binary.
//!
//! Help must answer before any verb code runs, a verb must refuse a flag it
//! does not declare, and `clear` must take exactly one form. Every run gets a
//! scratch `HOME`, `SCOUT_REGISTRY` and `SCOUT_CONTENT_DB`, and each help run
//! keeps an open stdin pipe that the test never writes or closes, so a run
//! that reads stdin blocks until the test kills it.

mod test_process;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use devscout_rs::cli::arg_scan::{row_for, VERBS};
use devscout_rs::store;
use devscout_rs::usage;

const HELP_LIMIT: Duration = Duration::from_secs(20);

fn temp_base(label: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-subcommand-help-{label}")))
        .canonicalize()
        .expect("canonicalize temp base")
}

fn write_source(root: &Path) {
    let src = root.join("src");
    fs::create_dir_all(&src).expect("create source dir");
    fs::write(
        src.join("Widget.cs"),
        "namespace Demo;\n\npublic class Widget\n{\n    public void Show() { }\n}\n",
    )
    .expect("write source file");
}

fn clear_usage() -> String {
    format!(
        "{}\n{}\n{}",
        usage::CLEAR_ALL_USAGE,
        usage::CLEAR_OLDER_THAN_USAGE,
        usage::CLEAR_SESSION_USAGE
    )
}

// The verbs the top-level command line lists, read from the constant itself
// rather than typed again here.
fn command_verbs() -> Vec<&'static str> {
    let list = usage::COMMANDS_USAGE
        .split('<')
        .nth(1)
        .and_then(|rest| rest.split('>').next())
        .expect("the command list names its verbs between angle brackets");
    list.split('|').collect()
}

fn expected_usage(verb: &str) -> String {
    let row = row_for(verb, &[]).unwrap_or_else(|| panic!("{verb} has no scan row"));
    devscout_rs::cli::arg_scan::usage_text(row)
}

// The status and stream a verb's unknown-flag refusal uses.
fn refusal_shape(verb: &str) -> (i32, bool) {
    match verb {
        "noop" | "parse" | "spans" | "extract-dump" | "hook" => (1, true),
        "export" => (2, true),
        _ => (2, false),
    }
}

struct World {
    base: test_process::TestPath,
    home: test_process::TestPath,
    registry: test_process::TestPath,
    content: crate::test_process::TestPath,
    git_root: crate::test_process::TestPath,
    plain_root: crate::test_process::TestPath,
    outside: crate::test_process::TestPath,
}

impl World {
    // A Git root and a plain `.scout` root, both initialized and mapped and
    // both holding a real cache store, plus a directory outside any root.
    fn build(label: &str) -> World {
        let base = temp_base(label);
        let home = base.join("home");
        fs::create_dir_all(&home).expect("create home dir");
        let registry = home.join("repos.json");
        let content = home.join("content.db");

        let git_root = base.join("git-root");
        fs::create_dir_all(&git_root).expect("create git root");
        write_source(&git_root);
        let status = test_process::git_command()
            .args(["init", "-q", "."])
            .current_dir(&git_root)
            .stdin(Stdio::null())
            .status()
            .expect("git must be on PATH");
        assert!(status.success(), "git init failed");

        let plain_root = base.join("plain-root");
        fs::create_dir_all(&plain_root).expect("create plain root");
        write_source(&plain_root);

        let outside = base.join("outside");
        fs::create_dir_all(&outside).expect("create outside dir");

        let world = World {
            base,
            home,
            registry,
            content,
            git_root,
            plain_root,
            outside,
        };
        for root in [&world.git_root, &world.plain_root] {
            let out = world.run(root, &["init", "--no-hooks"]);
            assert!(
                out.status.success(),
                "init in {}: {}",
                root.display(),
                String::from_utf8_lossy(&out.stderr)
            );
            seed_row(root, "seed-1111", "src/Widget.cs");
        }
        world
    }

    fn run(&self, dir: &Path, args: &[&str]) -> Output {
        test_process::devscout_command()
            .current_dir(dir)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", &self.registry)
            .env("SCOUT_CONTENT_DB", &self.content)
            .env("SCOUT_TELEMETRY", "1")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .expect("devscout must run")
    }

    fn run_help(&self, dir: &Path, args: &[&str]) -> Output {
        let child = test_process::devscout_command()
            .current_dir(dir)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", &self.registry)
            .env("SCOUT_CONTENT_DB", &self.content)
            .env("SCOUT_TELEMETRY", "1")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("devscout must run");
        test_process::wait_with_output_deadline(child, HELP_LIMIT)
    }
}

fn seed_row(root: &Path, session_id: &str, rel_path: &str) {
    let conn = store::open_store(root).expect("open the cache store");
    store::record_fresh(
        &conn,
        &store::RecordFresh {
            session_id,
            agent_id: "",
            rel_path,
            sha256: "sha",
            size: 10,
            mtime: 1,
            lines: 1,
            delivered: true,
        },
    )
    .expect("seed a freshness row");
}

fn cache_db(root: &Path) -> PathBuf {
    root.join(".scout/cache.db")
}

// Every path under the given roots with its bytes, so a run that creates,
// removes or rewrites anything is visible as a difference. Directories are
// entries too, so an empty directory a run creates still counts.
fn snapshot(roots: &[&Path]) -> BTreeMap<PathBuf, Vec<u8>> {
    fn collect(path: &Path, map: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if meta.is_dir() {
            map.insert(path.to_path_buf(), b"<dir>".to_vec());
            let mut entries: Vec<PathBuf> = fs::read_dir(path)
                .expect("read a snapshot directory")
                .map(|entry| entry.expect("snapshot entry").path())
                .collect();
            entries.sort();
            for entry in entries {
                collect(&entry, map);
            }
        } else if meta.is_file() {
            map.insert(
                path.to_path_buf(),
                fs::read(path).expect("read a snapshot file"),
            );
        } else {
            map.insert(path.to_path_buf(), b"<other>".to_vec());
        }
    }
    let mut map = BTreeMap::new();
    for root in roots {
        collect(root, &mut map);
    }
    map
}

fn assert_unchanged(
    before: &BTreeMap<PathBuf, Vec<u8>>,
    after: &BTreeMap<PathBuf, Vec<u8>>,
    what: &str,
) {
    let created: Vec<&PathBuf> = after
        .keys()
        .filter(|path| !before.contains_key(*path))
        .collect();
    let removed: Vec<&PathBuf> = before
        .keys()
        .filter(|path| !after.contains_key(*path))
        .collect();
    assert!(
        created.is_empty() && removed.is_empty(),
        "{what} changed the path set: created {created:?}, removed {removed:?}"
    );
    let changed: Vec<&PathBuf> = before
        .iter()
        .filter(|(path, bytes)| after.get(*path) != Some(bytes))
        .map(|(path, _)| path)
        .collect();
    assert!(changed.is_empty(), "{what} rewrote {changed:?}");
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr is UTF-8")
}

#[test]
fn subcommand_help_ac_1_every_verb_answers_help_and_changes_no_state() {
    crate::test_process::run_test(None, || {
        let world = World::build("ac1");
        let top_level = stdout_of(&world.run(&world.outside, &["help"]));
        let roots = [&world.git_root, &world.plain_root, &world.outside];
        for verb in command_verbs().into_iter().chain(["help"]) {
            let expected = if verb == "help" {
                top_level.clone()
            } else {
                format!("{}\n", expected_usage(verb))
            };
            for flag in ["--help", "-h"] {
                for root in &roots {
                    let before = snapshot(&[&world.home, root]);
                    let out = world.run_help(root, &[verb, flag]);
                    let after = snapshot(&[&world.home, root]);
                    let what = format!("{verb} {flag} in {}", root.display());
                    assert_eq!(out.status.code(), Some(0), "{what}: {out:?}");
                    assert_eq!(stdout_of(&out), expected, "{what}");
                    assert!(out.stderr.is_empty(), "{what} wrote to stderr");
                    assert_unchanged(&before, &after, &what);
                }
            }
        }
    })
}

#[test]
fn subcommand_help_ac_2_help_wins_in_every_position() {
    crate::test_process::run_test(None, || {
        let world = World::build("ac2");
        let git_root = world.git_root.to_string_lossy().into_owned();
        let clear_expected = format!("{}\n", clear_usage());
        let compiler_group = format!(
            "{}\n{}\n{}\n{}\n",
            usage::COMPILER_FACTS_USAGE,
            usage::COMPILER_FACTS_RUN_USAGE,
            usage::COMPILER_FACTS_IMPORT_USAGE,
            usage::COMPILER_FACTS_STATUS_USAGE
        );
        let cases: Vec<(Vec<&str>, String)> = vec![
            (
                vec!["init", "src", "--help"],
                format!("{}\n", usage::INIT_USAGE),
            ),
            (
                vec!["init", "--label", "--help"],
                format!("{}\n", usage::INIT_USAGE),
            ),
            (
                vec!["map", "--no-semantic", "-h"],
                format!("{}\n", usage::MAP_USAGE),
            ),
            (vec!["clear", "--session", "abc", "--help"], clear_expected),
            (
                vec!["refs", "Foo", "--help"],
                format!("{}\n", usage::REFS_USAGE),
            ),
            (
                vec!["hook", "read", "--help"],
                format!("{}\n", usage::HOOK_USAGE),
            ),
            (
                vec!["compiler-facts", "run", "--help"],
                format!("{}\n", usage::COMPILER_FACTS_RUN_USAGE),
            ),
            (
                vec!["-C", git_root.as_str(), "refs", "Foo", "--help"],
                format!("{}\n", usage::REFS_USAGE),
            ),
            (vec!["compiler-facts", "--help"], compiler_group.clone()),
            (vec!["compiler-facts", "bogus", "-h"], compiler_group),
            (
                vec!["hook", "bogus", "--help"],
                format!("{}\n", usage::HOOK_USAGE),
            ),
        ];
        for (args, expected) in cases {
            let before = snapshot(&[&world.home, &world.outside]);
            let out = world.run_help(&world.outside, &args);
            let after = snapshot(&[&world.home, &world.outside]);
            let what = format!("{args:?}");
            assert_eq!(out.status.code(), Some(0), "{what}: {out:?}");
            assert_eq!(stdout_of(&out), expected, "{what}");
            assert!(out.stderr.is_empty(), "{what} wrote to stderr");
            assert_unchanged(&before, &after, &what);
        }
    })
}

#[test]
fn subcommand_help_ac_3_an_unknown_flag_is_refused_before_any_work() {
    crate::test_process::run_test(None, || {
        let world = World::build("ac3");
        let mut cases: Vec<(Vec<&str>, &str)> = vec![
            (vec!["init", "--bogus"], "--bogus"),
            (vec!["map", "-x"], "-x"),
            (vec!["clear", "--bogus"], "--bogus"),
            (vec!["refs", "Foo", "--jsno"], "--jsno"),
            (vec!["find", "-foo"], "-foo"),
            (vec!["find", "Record", "--json"], "--json"),
            (vec!["find", "PriceSource", "--compact"], "--compact"),
            (vec!["stats", "--bogus"], "--bogus"),
            (vec!["hook", "read", "--bogus"], "--bogus"),
            (vec!["noop", "--bogus"], "--bogus"),
            (vec!["refs", "Foo", "--pick", "1", "--jsno"], "--jsno"),
        ];
        for verb in command_verbs() {
            if !cases
                .iter()
                .any(|(args, _)| args.first().copied() == Some(verb))
            {
                cases.push((vec![verb, "--bogus"], "--bogus"));
            }
        }
        for (args, token) in cases {
            let verb = args[0];
            let expected = format!(
                "error: unrecognized argument '{token}'\n{}",
                expected_usage(verb)
            );
            let (code, on_stderr) = refusal_shape(verb);
            for root in [&world.git_root, &world.plain_root, &world.outside] {
                let before = snapshot(&[&world.home, root]);
                let out = world.run(root, &args);
                let after = snapshot(&[&world.home, root]);
                let what = format!("{args:?} in {}", root.display());
                assert_eq!(out.status.code(), Some(code), "{what}: {out:?}");
                if on_stderr {
                    assert_eq!(stderr_of(&out), format!("{expected}\n"), "{what}");
                    assert!(out.stdout.is_empty(), "{what} wrote to stdout");
                } else {
                    assert_eq!(stdout_of(&out), format!("{expected}\n"), "{what}");
                    assert!(out.stderr.is_empty(), "{what} wrote to stderr");
                }
                assert_unchanged(&before, &after, &what);
            }
        }
    })
}

#[test]
fn subcommand_help_ac_4_clear_takes_exactly_one_form() {
    crate::test_process::run_test(None, || {
        let world = World::build("ac4");
        let root = &world.plain_root;
        assert!(
            cache_db(root).exists(),
            "the fixture root has a cache store"
        );

        let out = world.run(root, &["clear", "--all"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(stdout_of(&out), "cache cleared\n");
        assert!(!cache_db(root).exists(), "clear --all removes cache.db");

        seed_row(root, "abc-1111", "src/Widget.cs");
        let bytes = fs::read(cache_db(root)).expect("read cache.db");
        for args in [
            vec!["clear"],
            vec!["clear", "src"],
            vec!["clear", "--older-than", "9999", "--session", "abc-1111"],
            vec!["clear", "--all", "--older-than", "9999"],
            vec!["clear", "--all", "--session", "abc-1111"],
            vec![
                "clear",
                "--all",
                "--older-than",
                "9999",
                "--session",
                "abc-1111",
            ],
        ] {
            let out = world.run(root, &args);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
            assert_eq!(stdout_of(&out), format!("{}\n", clear_usage()), "{args:?}");
            assert!(out.stderr.is_empty(), "{args:?} wrote to stderr");
            assert_eq!(
                fs::read(cache_db(root)).expect("cache.db stays"),
                bytes,
                "{args:?} touched the store"
            );
        }

        let out = world.run(root, &["clear", "--older-than", "9999"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(stdout_of(&out), "deleted 0 rows older than 9999d\n");

        let out = world.run(root, &["clear", "--session", "abc-1"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(stdout_of(&out), "deleted 1 row for session abc-1111\n");
    })
}

// Every `--flag` a usage text names, in order.
fn flags_in_usage(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'-' && bytes[index + 1] == b'-' {
            let start = index;
            index += 2;
            while index < bytes.len() && (bytes[index].is_ascii_lowercase() || bytes[index] == b'-')
            {
                index += 1;
            }
            found.push(&text[start..index]);
        } else {
            index += 1;
        }
    }
    found
}

// Whether the usage line that names the flag follows it with a value
// placeholder rather than closing the optional group.
fn usage_declares_value(text: &str, flag: &str) -> bool {
    let line = text
        .lines()
        .find(|line| line.contains(flag))
        .unwrap_or_else(|| panic!("no usage line names {flag}"));
    let after = &line[line.find(flag).unwrap() + flag.len()..];
    !matches!(
        after.trim_start().chars().next(),
        None | Some(']') | Some('|')
    )
}

#[test]
fn subcommand_help_ac_5_declared_flags_keep_their_behavior() {
    crate::test_process::run_test(None, || {
        for row in VERBS {
            let text = row.usage.join("\n");
            for flag in row.flags {
                assert!(
                    text.contains(flag.name),
                    "{} declares {} and its usage does not name it: {text}",
                    row.verb,
                    flag.name
                );
                assert_eq!(
                    usage_declares_value(&text, flag.name),
                    flag.takes_value,
                    "{} value marker for {}",
                    row.verb,
                    flag.name
                );
            }
            for flag in flags_in_usage(&text) {
                assert!(
                    row.flags.iter().any(|declared| declared.name == flag),
                    "{} usage names {flag} and the row does not declare it",
                    row.verb
                );
            }
        }

        // Each declared flag, with a value where it takes one, reaches the verb
        // instead of the refusal.
        let world = World::build("ac5-flags");
        for row in VERBS {
            for flag in row.flags {
                let mut args: Vec<&str> = vec![row.verb];
                if let Some(sub) = row.sub {
                    args.push(sub);
                }
                args.push(flag.name);
                if flag.takes_value {
                    args.push("x");
                }
                let dir = world.base.join(format!(
                    "flag-{}-{}-{}",
                    row.verb,
                    row.sub.unwrap_or("group"),
                    flag.name.trim_start_matches('-')
                ));
                fs::create_dir_all(&dir).expect("create flag dir");
                let out = world.run(&dir, &args);
                let text = format!("{}{}", stdout_of(&out), stderr_of(&out));
                assert!(
                    !text.contains("unrecognized argument"),
                    "{args:?} was refused: {text}"
                );
            }
        }

        // The declared flags still do their work.
        let root = world.base.join("declared");
        fs::create_dir_all(&root).expect("create declared root");
        write_source(&root);
        let status = test_process::git_command()
            .args(["init", "-q", "."])
            .current_dir(&root)
            .stdin(Stdio::null())
            .status()
            .expect("git must be on PATH");
        assert!(status.success(), "git init failed");

        let out = world.run(
            &root,
            &["init", "--label", "L", "--no-hooks", "--no-map", "src"],
        );
        assert!(
            out.status.success(),
            "init with declared flags: {}",
            stderr_of(&out)
        );
        let registry: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&world.registry).expect("read the registry"))
                .expect("the registry is valid JSON");
        let entry = registry["roots"]
            .as_array()
            .expect("the registry roots array")
            .iter()
            .find(|entry| entry["root"].as_str() == Some(root.to_string_lossy().as_ref()))
            .unwrap_or_else(|| panic!("the registry has no entry for {}", root.display()));
        assert_eq!(entry["label"].as_str(), Some("L"), "{entry}");
        assert_eq!(entry["scope"].as_array().map(Vec::len), Some(1), "{entry}");
        assert_eq!(entry["scope"][0].as_str(), Some("src"), "{entry}");

        let out = world.run(&root, &["map", "--refresh", "--no-semantic", "src"]);
        assert!(out.status.success(), "map with declared flags: {out:?}");
        assert!(stdout_of(&out).contains("under src"), "{}", stdout_of(&out));
    })
}

fn has_single_bare_clear_breaking_note(changelog: &str) -> bool {
    let mut section = "";
    let mut expected = "[Unreleased]";
    let mut note_section = None;
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = heading;
            if let Some(suffix) = heading.strip_prefix("[0.11.0]") {
                let Some(date) = suffix.strip_prefix(" - ") else {
                    return false;
                };
                if date.len() != 10
                    || !date.bytes().enumerate().all(|(index, byte)| match index {
                        4 | 7 => byte == b'-',
                        _ => byte.is_ascii_digit(),
                    })
                {
                    return false;
                }
                expected = heading;
            }
        } else if line.starts_with("- **Breaking: bare `clear` ")
            && note_section.replace(section).is_some()
        {
            return false;
        }
    }
    note_section == Some(expected)
}

#[test]
fn bare_clear_breaking_note_tracks_the_release_cut() {
    let unreleased = "## [Unreleased]\n\n";
    let release = "## [0.11.0] - 2026-12-20\n\n";
    let later = "## [0.12.0] - 2027-01-15\n\n- Later release note.\n\n";
    let note = "- **Breaking: bare `clear` no longer removes the freshness cache.**\n\n";
    let upgrade = "### Upgrade\n\n- Replace bare `clear` with `clear --all`.\n";

    for changelog in [
        format!("{unreleased}{note}{upgrade}"),
        format!("{unreleased}{release}{note}{upgrade}"),
        format!("{unreleased}{later}{release}{note}{upgrade}"),
    ] {
        assert!(
            has_single_bare_clear_breaking_note(&changelog),
            "{changelog}"
        );
    }

    for changelog in [
        format!("{unreleased}{release}{upgrade}"),
        format!("{unreleased}{release}- **Breaking: another change.**\n{upgrade}"),
        format!("{unreleased}{release}{note}{note}"),
        format!("{unreleased}{note}{release}{note}"),
        format!("{unreleased}{release}## Other changes\n\n{note}"),
        format!("{unreleased}{note}{release}"),
        format!("{unreleased}{later}{note}{release}"),
        format!("{unreleased}## [0.11.0]\n\n{note}"),
    ] {
        assert!(
            !has_single_bare_clear_breaking_note(&changelog),
            "{changelog}"
        );
    }
}

#[test]
fn subcommand_help_ac_6_one_usage_source_and_the_generated_pages() {
    crate::test_process::run_test(None, || {
        let world = World::build("ac6");
        for verb in command_verbs() {
            let out = world.run_help(&world.outside, &[verb, "--help"]);
            let expected = format!("{}\n", expected_usage(verb));
            assert_eq!(stdout_of(&out), expected, "{verb} --help");
        }

        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cli = fs::read_to_string(repo.join("docs/reference/cli.md")).expect("read cli.md");
        assert!(
            cli.contains("devscout clear --all"),
            "cli.md names clear --all"
        );
        assert!(
            cli.contains("error: unrecognized argument '--json'"),
            "cli.md shows the refusal"
        );
        assert!(
            cli.contains("usage: devscout init [scope ...]"),
            "cli.md shows init's usage"
        );
        let exit_codes = fs::read_to_string(repo.join("docs/reference/exit-codes.md"))
            .expect("read exit-codes.md");
        assert!(
            exit_codes.contains("unknown-flag refusal"),
            "exit-codes.md names the refusal"
        );
        let call_site = fs::read_to_string(repo.join("docs/reference/call-site-evidence.md"))
            .expect("read call-site-evidence.md");
        assert!(
            call_site.contains("error: unrecognized argument '--json'"),
            "call-site-evidence.md names the refusal of find --json"
        );
        let hooks =
            fs::read_to_string(repo.join("docs/guides/agent-hooks.md")).expect("read hooks guide");
        assert!(
            hooks.contains("clear --all"),
            "agent-hooks.md names clear --all"
        );
        let changelog = fs::read_to_string(repo.join("CHANGELOG.md")).expect("read the changelog");
        assert!(
            has_single_bare_clear_breaking_note(&changelog),
            "the changelog records the bare-clear breaking change once in its release section"
        );
    })
}

#[test]
fn help_verb_refusal_ac_1_help_refuses_an_undeclared_flag_before_any_work() {
    crate::test_process::run_test(None, || {
        let world = World::build("help-refusal");
        for &root in &[&world.git_root, &world.plain_root, &world.outside] {
            for (args, token) in [
                (vec!["help", "--bogus"], "--bogus"),
                (vec!["help", "-x"], "-x"),
                (vec!["help", "foo", "--bogus"], "--bogus"),
                (vec!["help", "--bogus", "-x"], "--bogus"),
                (vec!["help", "--version"], "--version"),
            ] {
                let before = snapshot(&[&world.home, root]);
                let out = world.run(root, &args);
                let after = snapshot(&[&world.home, root]);
                let what = format!("{args:?} in {}", root.display());
                assert_eq!(out.status.code(), Some(2), "{what}: {out:?}");
                assert_eq!(
                    stdout_of(&out),
                    format!(
                        "error: unrecognized argument '{token}'\n{}\n",
                        usage::HELP_USAGE
                    ),
                    "{what}"
                );
                assert!(out.stderr.is_empty(), "{what} wrote to stderr");
                assert_unchanged(&before, &after, &what);
            }
        }

        for &root in &[&world.git_root, &world.plain_root, &world.outside] {
            let root_text = root.to_string_lossy().into_owned();
            let args = ["-C", root_text.as_str(), "help", "--bogus"];
            let before = snapshot(&[&world.home, &world.outside, root]);
            let out = world.run(&world.outside, &args);
            let after = snapshot(&[&world.home, &world.outside, root]);
            let what = format!("{args:?}");
            assert_eq!(out.status.code(), Some(2), "{what}: {out:?}");
            assert_eq!(
                stdout_of(&out),
                format!(
                    "error: unrecognized argument '--bogus'\n{}\n",
                    usage::HELP_USAGE
                ),
                "{what}"
            );
            assert!(out.stderr.is_empty(), "{what} wrote to stderr");
            assert_unchanged(&before, &after, &what);
        }
    })
}

#[test]
fn help_verb_refusal_ac_2_help_answers_keep_the_top_level_bytes() {
    crate::test_process::run_test(None, || {
        let world = World::build("help-bytes");
        let top_level = world.run_help(&world.outside, &["--help"]).stdout;
        let git_root = world.git_root.to_string_lossy().into_owned();
        for &root in &[&world.git_root, &world.plain_root, &world.outside] {
            for args in [
                vec!["help"],
                vec!["help", "--help"],
                vec!["help", "-h"],
                vec!["help", "--bogus", "--help"],
                vec!["help", "-h", "--bogus"],
                vec!["help", "-x", "-h"],
                vec!["help", "foo"],
            ] {
                let before = snapshot(&[&world.home, root]);
                let out = world.run_help(root, &args);
                let after = snapshot(&[&world.home, root]);
                let what = format!("{args:?} in {}", root.display());
                assert_eq!(out.status.code(), Some(0), "{what}: {out:?}");
                assert_eq!(out.stdout, top_level, "{what}");
                assert!(out.stderr.is_empty(), "{what} wrote to stderr");
                assert_unchanged(&before, &after, &what);
            }
        }

        let args = ["-C", git_root.as_str(), "help", "-h", "--bogus"];
        let before = snapshot(&[&world.home, &world.outside, &world.git_root]);
        let out = world.run_help(&world.outside, &args);
        let after = snapshot(&[&world.home, &world.outside, &world.git_root]);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        assert_eq!(out.stdout, top_level, "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?} wrote to stderr");
        assert_unchanged(&before, &after, "-C help -h --bogus");
    })
}

#[test]
fn help_verb_refusal_ac_3_the_rest_of_the_command_line_keeps_its_answers() {
    crate::test_process::run_test(None, || {
        let world = World::build("help-rest");
        let top_level = world.run_help(&world.outside, &["--help"]).stdout;
        for args in [&["--help", "--bogus"][..], &["-h", "-x"][..]] {
            let out = world.run_help(&world.outside, args);
            assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
            assert_eq!(out.stdout, top_level, "{args:?}");
            assert!(out.stderr.is_empty(), "{args:?} wrote to stderr");
        }
        for args in [&["frobnicate"][..], &["frobnicate", "--bogus"][..]] {
            let out = world.run(&world.outside, args);
            assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
            assert_eq!(
                stderr_of(&out),
                format!("{}\n", usage::COMMANDS_USAGE),
                "{args:?}"
            );
            assert!(out.stdout.is_empty(), "{args:?} wrote to stdout");
        }
        assert!(!command_verbs().contains(&"help"));

        for row in VERBS.iter().filter(|row| row.verb != "help") {
            let mut args = vec![row.verb];
            if let Some(sub) = row.sub {
                args.push(sub);
            }
            args.push("--help");
            let expected = format!("{}\n", devscout_rs::cli::arg_scan::usage_text(row));
            for &root in &[&world.git_root, &world.plain_root, &world.outside] {
                let out = world.run_help(root, &args);
                let what = format!("{args:?} in {}", root.display());
                assert_eq!(out.status.code(), Some(0), "{what}: {out:?}");
                assert_eq!(stdout_of(&out), expected, "{what}");
                assert!(out.stderr.is_empty(), "{what} wrote to stderr");
            }
        }
    })
}

#[test]
fn help_verb_refusal_ac_4_one_usage_source_and_the_generated_page() {
    crate::test_process::run_test(None, || {
        assert_eq!(usage::HELP_USAGE, "usage: devscout help");
        let row = row_for("help", &[]).expect("help has a scan row");
        assert_eq!(
            devscout_rs::cli::arg_scan::usage_text(row),
            usage::HELP_USAGE
        );

        let world = World::build("help-page");
        let out = world.run_help(&world.outside, &["help", "--bogus"]);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert_eq!(
            stdout_of(&out),
            format!(
                "error: unrecognized argument '--bogus'\n{}\n",
                usage::HELP_USAGE
            )
        );
        assert!(out.stderr.is_empty(), "the refusal wrote to stderr");

        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cli = fs::read_to_string(repo.join("docs/reference/cli.md")).expect("read cli.md");
        let block = format!("```text\n{}\n```", usage::HELP_USAGE);
        assert_eq!(
            cli.matches(&block).count(),
            1,
            "cli.md renders HELP_USAGE once"
        );
        let position = cli
            .find(&block)
            .expect("cli.md carries the HELP_USAGE block");
        let heading = cli[..position]
            .lines()
            .filter(|line| line.starts_with('#'))
            .last();
        assert_eq!(
            heading,
            Some("### help"),
            "the block sits under its own heading"
        );
        assert!(
            cli.contains("top-level help text"),
            "the page says that help answers with the top-level help text"
        );
        assert!(
            cli.contains("refused with exit 2"),
            "the page says that help refuses an undeclared flag"
        );

        let pages =
            fs::read_to_string(repo.join("tests/docs_sync/pages.rs")).expect("read pages.rs");
        assert!(pages.contains("(\"HELP_USAGE\", usage::HELP_USAGE)"));
        assert!(pages.contains("(\"help\", \"HELP_USAGE\")"));

        let changelog = fs::read_to_string(repo.join("CHANGELOG.md")).expect("read the changelog");
        assert!(changelog.contains("A verb refuses a flag it does not declare"));
    })
}
