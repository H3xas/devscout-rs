//! The private index copy seen from outside: the started binary for the query
//! and `map` callers, and parallel processes that read one stale tree while
//! its real index is rewritten.

#![cfg(unix)]

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use devscout_rs::freshness::status::git_status_paths;
use fixture::{freshness_of, git, state_of, stdout_of, Fixture, BASELINE};

const TRACKED: [&str; 2] = ["src/IWidget.cs", "src/WidgetImpl.cs"];

/// New modification times, same bytes, whole seconds in the past: a copy Git
/// writes now is newer than each touched file, so none is racily clean.
fn touch(root: &Path, names: &[&str]) {
    touch_ago(root, names, 30);
}

// Some Git builds compare stat times in whole seconds, so successive touches
// of one file lie whole seconds apart.
fn touch_ago(root: &Path, names: &[&str], seconds: u64) {
    let past = SystemTime::now() - Duration::from_secs(seconds);
    for name in names {
        fs::File::options()
            .write(true)
            .open(root.join(name))
            .unwrap()
            .set_modified(past)
            .unwrap();
    }
}

fn status_dir(root: &Path) -> PathBuf {
    root.join(".git").join("scout").join("status-index")
}

fn entries(root: &Path) -> BTreeSet<String> {
    match fs::read_dir(status_dir(root)) {
        Ok(read) => read
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => BTreeSet::new(),
    }
}

fn copies(root: &Path) -> Vec<PathBuf> {
    entries(root)
        .into_iter()
        .filter(|name| name.ends_with(".pair"))
        .map(|name| status_dir(root).join(name))
        .collect()
}

/// Entries that are neither a kept copy nor a reader lock: snapshots,
/// snapshot locks and the earlier build's forms.
fn leftovers(root: &Path) -> Vec<String> {
    entries(root)
        .into_iter()
        .filter(|name| !name.ends_with(".pair") && !name.ends_with(".readers"))
        .collect()
}

fn diff_files(root: &Path, index: &Path) -> String {
    let extracted = if index.extension().is_some_and(|e| e == "pair") {
        let bytes = fs::read(index).unwrap();
        let mut remaining = bytes.as_slice();
        let mut line = || {
            let end = remaining.iter().position(|b| *b == b'\n').unwrap();
            let text = std::str::from_utf8(&remaining[..end]).unwrap();
            remaining = &remaining[end + 1..];
            text
        };
        assert_eq!(line(), "scout-status-pair 1");
        let header = line();
        let mut fields = header.split(' ');
        assert_eq!(fields.next(), Some("record"));
        let length: usize = fields.next().unwrap().parse().unwrap();
        assert_eq!(fields.next().unwrap().len(), 64);
        assert_eq!(fields.next(), None);
        remaining = &remaining[length..];
        let end = remaining.iter().position(|b| *b == b'\n').unwrap();
        let length: usize = std::str::from_utf8(&remaining[..end])
            .unwrap()
            .strip_prefix("index ")
            .unwrap()
            .parse()
            .unwrap();
        remaining = &remaining[end + 1..];
        assert_eq!(length, remaining.len());
        let scratch = test_process::fresh_dir("scout-pair-diff");
        let path = scratch.join("index");
        fs::write(&path, remaining).unwrap();
        Some(path)
    } else {
        None
    };
    let out = test_process::git_command()
        .args(["diff-files", "--name-only"])
        .current_dir(root)
        .env(
            "GIT_INDEX_FILE",
            extracted.as_ref().map(|p| p.as_path()).unwrap_or(index),
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    drop(extracted);
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn assert_copy_refreshed(fx: &Fixture) {
    let found = copies(&fx.root);
    assert_eq!(found.len(), 1, "one copy: {found:?}");
    assert_eq!(diff_files(&fx.root, &found[0]), "");
    assert_eq!(
        diff_files(&fx.root, &fx.root.join(".git/index")),
        TRACKED.join("\n")
    );
}

#[test]
fn private_status_index_ac_1_a_query_refreshes_the_copy() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("psi-ac1-query", BASELINE);
        touch(&fx.root, &TRACKED);

        let out = fx.run(&["refs", "IWidget", "--json"]);

        assert!(out.status.success(), "{out:?}");
        assert_eq!(state_of(&out), "fresh");
        assert_copy_refreshed(&fx);
    })
}

#[test]
fn private_status_index_ac_1_a_map_refreshes_the_copy() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("psi-ac1-map", BASELINE);
        touch(&fx.root, &TRACKED);

        let out = fx.run(&["map", "."]);

        assert!(out.status.success(), "{out:?}");
        assert_copy_refreshed(&fx);
    })
}

fn run_with_env(fx: &Fixture, envs: &[(&str, &str)], args: &[&str]) -> Output {
    let mut cmd = test_process::devscout_command();
    cmd.args(args)
        .current_dir(&fx.root)
        .env("HOME", &fx.home)
        .env("XDG_CONFIG_HOME", &fx.home)
        .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", fx.home.join("content.db"));
    for (name, value) in envs {
        cmd.env(name, value);
    }
    cmd.output().expect("devscout must run")
}

#[test]
fn private_status_index_ac_5_a_caller_chosen_index_takes_the_shared_read() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("psi-ac5-env", BASELINE);
        fs::remove_dir_all(status_dir(&fx.root)).unwrap();
        fx.write("src/WidgetImpl.cs", "namespace App.Widgets.Impl { }\n");
        let index = fx.root.join(".git/index");

        let chosen = run_with_env(
            &fx,
            &[("GIT_INDEX_FILE", index.to_str().unwrap())],
            &["refs", "IWidget", "--json"],
        );

        assert!(!status_dir(&fx.root).exists(), "no status entry is created");
        let plain = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(stdout_of(&chosen), stdout_of(&plain));
        assert_eq!(state_of(&chosen), "stale");
    })
}

#[test]
fn private_status_index_ac_5_an_unparsable_private_answer_takes_the_shared_read() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("psi-ac5-parse", BASELINE);
        fx.write("src/WidgetImpl.cs", "namespace App.Widgets.Impl { }\n");
        let plain = fx.run(&["refs", "IWidget", "--json"]);

        let real = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8(real.stdout).unwrap().trim().to_string();
        let shim_dir = fx.base.join("parse-shim");
        fs::create_dir_all(&shim_dir).unwrap();
        let shim = shim_dir.join("git");
        fs::write(
        &shim,
        format!(
            "#!/bin/sh\nif [ -n \"$GIT_INDEX_FILE\" ]; then\n  for a in \"$@\"; do\n    if [ \"$a\" = \"status\" ]; then\n      printf 'not a record'\n      exit 0\n    fi\n  done\nfi\nexec '{real}' \"$@\"\n"
        ),
    )
    .unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!(
            "{}:{}",
            shim_dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );

        let shimmed = run_with_env(&fx, &[("PATH", &path)], &["refs", "IWidget", "--json"]);

        assert_eq!(stdout_of(&shimmed), stdout_of(&plain));
        assert_eq!(state_of(&shimmed), "stale");
        assert_eq!(
            copies(&fx.root),
            Vec::<PathBuf>::new(),
            "the copy is dropped"
        );
    })
}

#[test]
fn private_status_index_ac_5_a_query_after_the_shared_index_is_removed_answers_as_the_shared_read()
{
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("psi-ac5-shared", BASELINE);
        git(&fx.root, &["update-index", "--split-index"]);
        let warm = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&warm), "fresh", "{warm:?}");
        for entry in fs::read_dir(fx.root.join(".git")).unwrap() {
            let path = entry.unwrap().path();
            if path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("sharedindex.")
            {
                fs::remove_file(path).unwrap();
            }
        }
        let index = fx.root.join(".git/index");

        let private = fx.run(&["refs", "IWidget", "--json"]);
        let shared = run_with_env(
            &fx,
            &[("GIT_INDEX_FILE", index.to_str().unwrap())],
            &["refs", "IWidget", "--json"],
        );

        assert_eq!(freshness_of(&private), freshness_of(&shared));
        assert_eq!(state_of(&private), "unknown");
        assert_eq!(freshness_of(&private)["reason"], "git-unavailable");
    })
}

const CHILD_ROOT: &str = "SCOUT_PRIVATE_STATUS_INDEX_CHILD_ROOT";
const CHILD_TEST: &str = "stat_only_refresh_ac_6_child_read";
const CHILD_MARK: &str = "status-path=";
const READERS: usize = 8;
const FILE_COUNT: usize = 2_000;
const DIRTY: [&str; 3] = ["many/f0.txt", "many/f999.txt", "many/f1999.txt"];

/// The child side of the parallel test: one status read, printed. Without
/// the variable it does nothing, so the ordinary run passes it.
#[test]
fn stat_only_refresh_ac_6_child_read() {
    crate::test_process::run_test(None, || {
        let Some(root) = std::env::var_os(CHILD_ROOT) else {
            return;
        };
        let paths =
            git_status_paths(Path::new(&root), &[".".to_string()], None).expect("the read answers");
        for path in paths.utf8.iter().chain(&paths.lossy) {
            println!("{CHILD_MARK}{path}");
        }
    })
}

fn spawn_child(
    root: &test_process::TestPath,
    home: &test_process::TestPath,
) -> test_process::TestChild {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("SCOUT_REGISTRY", home.join("registry.json"))
        .env("SCOUT_CONTENT_DB", home.join("content.db"))
        .env(CHILD_ROOT, root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the child test executable");
    test_process::TestChild::new(child, vec![root.clone(), home.clone()])
}

// The test harness prints the child test's name without a line end, so the
// first printed path shares its line.
fn printed_paths(out: &Output) -> BTreeSet<String> {
    assert!(out.status.success(), "child failed: {out:?}");
    stdout_of(out)
        .lines()
        .filter_map(|line| line.split_once(CHILD_MARK))
        .map(|(_, path)| path.to_string())
        .collect()
}

#[test]
fn stat_only_refresh_ac_6_parallel_reads_agree_while_the_index_is_rewritten() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("psi-ac6");
        let names: Vec<String> = (0..FILE_COUNT).map(|i| format!("many/f{i}.txt")).collect();
        for name in &names {
            fx.write(name, "same bytes\n");
        }
        fx.commit_all("init");
        fs::create_dir(fx.root.join(".git/scout")).unwrap();
        for name in DIRTY {
            fx.write(name, "changed bytes\n");
        }
        let expected: BTreeSet<String> = DIRTY.iter().map(|s| (*s).to_string()).collect();

        for round in 0..3 {
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            touch(&fx.root, &refs);
            let mut children = Vec::new();
            for reader in 0..READERS {
                children.push(spawn_child(&fx.root, &fx.home));
                git(&fx.root, &["update-index", "-q", "--refresh"]);
                touch_ago(&fx.root, &refs[..10], 100 + 2 * reader as u64);
            }
            for child in children {
                let out = child.wait_with_output().unwrap();
                assert_eq!(printed_paths(&out), expected, "round {round}");
            }
            assert!(
                copies(&fx.root).len() <= 1,
                "round {round}: {:?}",
                entries(&fx.root)
            );
            assert_eq!(leftovers(&fx.root), Vec::<String>::new(), "round {round}");
        }
    })
}

#[test]
fn attribute_inputs_ac_10_parallel_reads_keep_one_pair() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("attribute-parallel");
        for n in 0..FILE_COUNT {
            fx.write(&format!("many/f{n}.txt"), "same bytes\r\n");
        }
        fx.write(".gitattributes", "# no rule\n");
        fx.commit_all("initial");
        fs::create_dir(fx.root.join(".git/scout")).unwrap();
        let names: Vec<_> = (0..FILE_COUNT).map(|n| format!("many/f{n}.txt")).collect();
        let refs: Vec<_> = names.iter().map(String::as_str).collect();
        touch(&fx.root, &refs);
        touch(&fx.root, &[".git/config", ".gitattributes"]);
        let first = spawn_child(&fx.root, &fx.home).wait_with_output().unwrap();
        assert!(printed_paths(&first).is_empty());
        let mut children = Vec::new();
        for reader in 0..READERS {
            children.push(spawn_child(&fx.root, &fx.home));
            if reader == READERS / 2 {
                fx.write(".gitattributes", "* text\n");
                let output = test_process::git_command()
                    .args(["update-index", "-q", "--refresh"])
                    .current_dir(&fx.root)
                    .output()
                    .unwrap();
                assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
            }
        }
        for child in children {
            printed_paths(&child.wait_with_output().unwrap());
        }
        let last = printed_paths(&spawn_child(&fx.root, &fx.home).wait_with_output().unwrap());
        let shared = test_process::clean_command(std::env::current_exe().unwrap())
            .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &fx.home)
            .env("XDG_CONFIG_HOME", &fx.home)
            .env("SCOUT_REGISTRY", fx.home.join("registry.json"))
            .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
            .env(CHILD_ROOT, &fx.root)
            .env("GIT_INDEX_FILE", fx.root.join(".git/index"))
            .output()
            .unwrap();
        assert_eq!(last, printed_paths(&shared));
        assert!(copies(&fx.root).len() <= 1);
        assert!(leftovers(&fx.root).is_empty());
    })
}

fn split_boundary_fixture(count: usize) -> Fixture {
    let names: Vec<String> = (0..count - BASELINE.len())
        .map(|i| format!("padding/f{i:03}.txt"))
        .collect();
    let mut files = BASELINE.to_vec();
    files.extend(names.iter().map(|name| (name.as_str(), "padding\n")));
    let (fx, _) = Fixture::mapped("ewah-boundary", &files);
    git(&fx.root, &["config", "splitIndex.maxPercentChange", "100"]);
    git(&fx.root, &["update-index", "--split-index"]);
    assert_eq!(git(&fx.root, &["ls-files"]).lines().count(), count);
    let tracked: Vec<&str> = files.iter().map(|file| file.0).collect();
    touch_ago(&fx.root, &tracked, 60);
    git(&fx.root, &["update-index", "-q", "--refresh"]);
    touch(&fx.root, &tracked);
    touch(&fx.root, &[".git/config"]);
    fx
}

#[derive(Debug, PartialEq, Eq)]
struct SplitInputState {
    index: Vec<u8>,
    identity: [u64; 7],
    shared: Vec<(PathBuf, Vec<u8>)>,
}

fn split_input_state(root: &Path) -> SplitInputState {
    use std::os::unix::fs::MetadataExt;
    let index = root.join(".git/index");
    let meta = fs::metadata(&index).unwrap();
    let identity = [
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime() as u64,
        meta.mtime_nsec() as u64,
        meta.ctime() as u64,
        meta.ctime_nsec() as u64,
    ];
    let shared: Vec<_> = fs::read_dir(root.join(".git"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("sharedindex.")
        })
        .map(|path| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    assert_eq!(shared.len(), 1);
    SplitInputState {
        index: fs::read(index).unwrap(),
        identity,
        shared,
    }
}

#[test]
fn split_ewah_ac_2_boundary_queries_retain_the_refreshed_pair_on_round_two() {
    crate::test_process::run_test(None, || {
        for count in [64, 65] {
            let fx = split_boundary_fixture(count);
            let before = split_input_state(&fx.root);
            assert!(!diff_files(&fx.root, &fx.root.join(".git/index")).is_empty());
            let mut retained = Vec::new();
            for round in 1..=2 {
                let private = fx.run(&["refs", "IWidget", "--json"]);
                assert!(
                    private.status.success(),
                    "{count} round {round}: {private:?}"
                );
                let found = copies(&fx.root);
                assert_eq!(
                    found.len(),
                    1,
                    "{count} round {round}: refreshed pair must be retained"
                );
                if round == 1 {
                    retained = found;
                } else {
                    assert_eq!(
                        found, retained,
                        "{count}: round two must retain the same copy path"
                    );
                }
                assert_eq!(diff_files(&fx.root, &retained[0]), "");
                let index = fx.root.join(".git/index");
                let shared = run_with_env(
                    &fx,
                    &[("GIT_INDEX_FILE", index.to_str().unwrap())],
                    &["refs", "IWidget", "--json"],
                );
                assert_eq!(stdout_of(&private), stdout_of(&shared));
                assert_eq!(split_input_state(&fx.root), before, "{count} round {round}");
            }
        }
    })
}

#[test]
fn fixture_cleanup_ac_2_raw_reader_retains_fixture_until_reaped() {
    test_process::run_test(None, || {
        let (child, base) = {
            let (fixture, _) = Fixture::mapped("leased-reader", BASELINE);
            let base = fixture.base.as_path().to_path_buf();
            (spawn_child(&fixture.root, &fixture.home), base)
        };
        let live = base.is_dir();
        let output = child.wait_with_output().unwrap();
        assert!(live);
        assert!(printed_paths(&output).is_empty());
        assert!(!base.exists());
    });
}
