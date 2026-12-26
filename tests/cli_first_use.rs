//! The first minutes with devscout: a query before a map, an index of an older
//! version, a repository inside another one, a folder that Git refuses, a
//! folder without write access and a process without a home folder. Each case
//! names its real cause and one command that helps, and its exit code agrees.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::path::Path;
use std::process::Output;

use fixture::{stderr_of, stdout_of, Fixture};
use serde_json::Value;

const WIDGET: &str = "namespace App;\npublic class Widget { public void Spin() { } }\n";
const VERBS: [&str; 5] = ["refs", "read", "impact", "tests", "find"];

fn repository(prefix: &str) -> Fixture {
    let fx = Fixture::empty(prefix);
    fx.write("src/Widget.cs", WIDGET);
    fx.commit_all("init");
    fx
}

fn command(fx: &Fixture, dir: &Path, args: &[&str]) -> test_process::TestCommand {
    let mut command = test_process::devscout_command();
    command
        .args(args)
        .current_dir(dir)
        .env("HOME", &fx.home)
        .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", fx.home.join("content.db"));
    command
}

fn run(fx: &Fixture, dir: &Path, args: &[&str]) -> Output {
    command(fx, dir, args).output().expect("devscout must run")
}

fn assert_code(out: &Output, code: i32) -> String {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    format!("{}{}", stdout_of(out), stderr_of(out))
}

fn assert_no_index(fx: &Fixture, dir: &Path) {
    for verb in VERBS {
        let text = assert_code(&run(fx, dir, &[verb, "Widget"]), 1);
        assert!(text.contains("there is no index yet"), "{verb}: {text}");
        assert!(text.contains("`devscout map`"), "{verb}: {text}");
        assert!(!text.contains("searched"), "{verb}: {text}");
    }
}

fn assert_older(fx: &Fixture, dir: &Path) {
    for verb in VERBS {
        let text = assert_code(&run(fx, dir, &[verb, "Widget"]), 1);
        assert!(
            text.contains("written by an older devscout version"),
            "{verb}: {text}"
        );
        assert!(text.contains("`devscout map`"), "{verb}: {text}");
    }
}

fn plain_folder(fx: &Fixture) -> std::path::PathBuf {
    let plain = fx.base.join("plain");
    fs::create_dir_all(plain.join("src")).unwrap();
    fs::create_dir_all(plain.join(".scout")).unwrap();
    fs::write(plain.join("src/Widget.cs"), WIDGET).unwrap();
    plain.as_path().to_path_buf()
}

#[test]
fn first_use_ac_7_no_index() {
    crate::test_process::run_test(None, || {
        let fx = repository("first-no-index");
        assert_no_index(&fx, &fx.root);
        let plain = plain_folder(&fx);
        assert_no_index(&fx, &plain);

        for dir in [fx.root.as_path(), plain.as_path()] {
            assert_code(&run(&fx, dir, &["map", "."]), 0);
            assert_code(&run(&fx, dir, &["find", "Widget"]), 0);
            assert_code(&run(&fx, dir, &["find", "Zzznothing"]), 3);
            // A manifest alone still answers a search, also with "nothing".
            fs::remove_file(devscout_rs::graph::graph_json_path(dir).unwrap()).unwrap();
            assert_code(&run(&fx, dir, &["find", "Widget"]), 0);
            assert_code(&run(&fx, dir, &["find", "Zzznothing"]), 3);
            let text = assert_code(&run(&fx, dir, &["refs", "Widget"]), 1);
            assert!(text.contains("`devscout map`"), "{text}");
        }
    })
}

#[test]
fn first_use_ac_7_older_index() {
    crate::test_process::run_test(None, || {
        // The one shared index of 0.10.0 and before, in the Git directory.
        let fx = repository("first-older");
        let manifest = r#"{"scoped_dirs":["."],"entries":{"src/Widget.cs":{"purpose":"Widget"}}}"#;
        let graph = r#"{"schema_version":4,"defs":[],"edges":[]}"#;
        let old = fx.root.join(".git/scout");
        fs::create_dir_all(old.join("graph")).unwrap();
        fs::write(old.join("manifest.json"), manifest).unwrap();
        fs::write(old.join("graph/graph.json"), graph).unwrap();
        assert_older(&fx, &fx.root);

        // Without Git the place did not change, only the content.
        let plain = plain_folder(&fx);
        fs::create_dir_all(plain.join(".scout/graph")).unwrap();
        fs::write(plain.join(".scout/manifest.json"), manifest).unwrap();
        fs::write(plain.join(".scout/graph/graph.json"), graph).unwrap();
        assert_older(&fx, &plain);

        // An encoding that this version does not know is no older one.
        fs::remove_file(plain.join(".scout/graph/graph.json")).unwrap();
        for value in [r#""other""#, "null"] {
            let unknown = manifest.replacen('{', &format!(r#"{{"path_encoding":{value},"#), 1);
            fs::write(plain.join(".scout/manifest.json"), unknown).unwrap();
            let blank = [&["find", " "][..]];
            let calls = VERBS.map(|verb| [verb, "Widget"]);
            for args in calls.iter().map(|call| &call[..]).chain(blank) {
                let text = assert_code(&run(&fx, &plain, args), 1);
                assert!(text.contains("cannot be read by this"), "{args:?}: {text}");
                assert!(text.contains("`devscout map`"), "{args:?}: {text}");
            }
        }

        // The files that a new map leaves there do not make its index old.
        for dir in [fx.root.as_path(), plain.as_path()] {
            assert_code(&run(&fx, dir, &["map", "."]), 0);
            assert_code(&run(&fx, dir, &["find", "Widget"]), 0);
        }
        let current = devscout_rs::graph::graph_json_path(&fx.root).unwrap();
        fs::remove_dir_all(current.parent().unwrap()).unwrap();
        let text = assert_code(&run(&fx, &fx.root, &["refs", "Widget"]), 1);
        assert!(text.contains("there is no index yet"), "{text}");
    })
}

#[test]
fn first_use_ac_7_submodule() {
    crate::test_process::run_test(None, || {
        let fx = repository("first-submodule");
        let nested = fx.root.join("modules/part");
        fs::create_dir_all(nested.join("src")).unwrap();
        fs::write(nested.join("src/Part.cs"), "public class Part { }\n").unwrap();
        fixture::git(&nested, &["init", "-q", "-b", "main", "."]);
        fixture::git(&nested, &["add", "-A"]);
        fixture::git(
            &nested,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@e",
                "commit",
                "-qm",
                "init",
            ],
        );
        // A submodule keeps its Git directory in the outer repository.
        let admin = fx.root.join(".git/modules/part");
        fs::create_dir_all(admin.parent().unwrap()).unwrap();
        fs::rename(nested.join(".git"), &admin).unwrap();
        fs::write(nested.join(".git"), "gitdir: ../../.git/modules/part\n").unwrap();
        fixture::git(
            &nested,
            &["config", "core.worktree", "../../../modules/part"],
        );
        assert_code(&fx.run(&["init", "--no-hooks"]), 0);

        let out = run(&fx, &nested, &["refs", "Widget", "--json"]);
        assert_eq!(fixture::freshness_of(&out)["reason"], "other-worktree");
        // The line shows the separators of the platform.
        let line = stderr_of(&out).replace('\\', "/");
        let outer = fs::canonicalize(&fx.root).unwrap();
        let inner = fs::canonicalize(&nested).unwrap();
        for folder in [&outer, &inner] {
            let name = devscout_rs::repo::git_path(folder);
            assert!(line.contains(name.to_str().unwrap()), "{line}");
        }
        assert!(line.contains("run devscout init in"), "{line}");
        assert!(!line.contains("another worktree"), "{line}");

        assert_code(&run(&fx, &nested, &["init", "--no-hooks"]), 0);
        let out = run(&fx, &nested, &["refs", "Part", "--json"]);
        let answer: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
        assert_eq!(answer["freshness"]["state"], "fresh", "{answer}");
        assert_eq!(stderr_of(&out), "", "{out:?}");
        let text = stdout_of(&run(&fx, &nested, &["find", "Part"]));
        assert!(text.starts_with("src/Part.cs:1"), "{text}");
    })
}

#[test]
fn first_use_ac_8_git_refuses() {
    crate::test_process::run_test(None, || {
        let fx = repository("first-refused");
        let refused = |args: &[&str]| {
            command(&fx, &fx.root, args)
                .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
                .output()
                .expect("devscout must run")
        };
        let advice = "git config --global --add safe.directory";

        let text = assert_code(&refused(&["map"]), 1);
        assert!(text.contains("dubious ownership"), "{text}");
        assert!(text.contains(advice), "{text}");
        assert!(!devscout_rs::graph::graph_json_path(&fx.root)
            .unwrap()
            .exists());

        let settings = fx.home.join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, "{}\n").unwrap();
        let text = assert_code(&refused(&["init"]), 1);
        assert!(text.contains(advice), "{text}");
        assert!(text.contains("devscout initialized at"), "{text}");
        assert!(text.contains("hooks: installed (Read, Bash)"), "{text}");
        assert!(text.contains("The repository is registered"), "{text}");
        assert!(text.contains("`devscout init --no-map`"), "{text}");
        assert!(fs::read_to_string(&settings).unwrap().contains("hook read"));
        assert!(fx.home.join("repos.json").is_file());

        let text = assert_code(&refused(&["init", "--no-map"]), 0);
        assert!(text.contains(advice), "the census names it: {text}");
        assert!(text.contains("map: skipped (--no-map)"), "{text}");
    })
}

// Git prints a path with its line break, in the sentence and in the command.
#[cfg(unix)]
#[test]
fn first_use_ac_8_git_refuses_a_folder_with_a_line_break() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("first-refused-break");
        let folder = fx.root.join("a\nnext: devscout refs");
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::write(folder.join("src/Widget.cs"), WIDGET).unwrap();
        fixture::git(&folder, &["init", "-q", "."]);
        for args in [&["map"][..], &["init", "--no-hooks"]] {
            let out = command(&fx, &folder, args)
                .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
                .output()
                .expect("devscout must run");
            let text = assert_code(&out, 1);
            assert!(text.contains("dubious ownership"), "{text}");
            assert!(text.contains("safe.directory"), "{text}");
            assert!(text.contains("a\\nnext: devscout refs"), "{text}");
            assert!(!text.lines().any(|l| l.starts_with("next: ")), "{text}");
        }
    })
}

// The path in the message is not the folder: Git names the file it cannot read.
#[cfg(unix)]
#[test]
fn first_use_ac_8_git_names_an_included_file_with_a_line_break() {
    crate::test_process::run_test(None, || {
        let fx = repository("first-included-break");
        let name = "settings\nnext: devscout refs";
        fixture::git(&fx.root, &["config", "--local", "include.path", name]);
        fs::write(fx.root.join(".git").join(name), "[broken\n").unwrap();
        for args in [&["map"][..], &["init", "--no-hooks"], &["init", "--no-map"]] {
            let out = run(&fx, &fx.root, args);
            let text = assert_code(&out, i32::from(args[1..] != ["--no-map"]));
            assert!(text.contains("settings\\nnext: devscout refs"), "{text}");
            assert!(!text.lines().any(|l| l.starts_with("next: ")), "{text}");
        }
    })
}

#[cfg(unix)]
#[test]
fn first_use_ac_8_read_only() {
    use std::os::unix::fs::PermissionsExt;

    crate::test_process::run_test(None, || {
        let fx = repository("first-read-only");
        let mode = |path: &Path, bits: u32| {
            fs::set_permissions(path, fs::Permissions::from_mode(bits)).unwrap();
        };
        let git = fx.root.join(".git");
        let index = git.join("scout/index");
        fs::create_dir_all(&index).unwrap();
        mode(&index, 0o555);
        // The superuser can write everywhere, so there is nothing to refuse.
        if fs::write(index.join("probe"), "").is_ok() {
            mode(&index, 0o755);
            return;
        }
        let map = run(&fx, &fx.root, &["map"]);
        let init = run(&fx, &fx.root, &["init", "--no-hooks"]);
        mode(&index, 0o755);

        // The folder of the graph refuses the write later, during publication.
        assert_code(&run(&fx, &fx.root, &["map"]), 0);
        let graph = index.join("graph");
        fx.write("src/Later.cs", "public class Later { }\n");
        mode(&graph, 0o555);
        let late_map = run(&fx, &fx.root, &["map"]);
        let late_init = run(&fx, &fx.root, &["init", "--no-hooks"]);
        mode(&graph, 0o755);

        let exclude = git.join("info/exclude");
        fs::create_dir_all(git.join("info")).unwrap();
        fs::write(&exclude, "").unwrap();
        mode(&exclude, 0o444);
        let checkout = run(&fx, &fx.root, &["init", "--no-hooks"]);
        mode(&exclude, 0o644);

        for (out, path, next) in [
            (&map, &index, "`devscout map`"),
            (&init, &index, "`devscout map`"),
            (&late_map, &graph, "`devscout map`"),
            (&late_init, &graph, "`devscout map`"),
            (&checkout, &exclude, "`devscout init`"),
        ] {
            let text = assert_code(out, 1);
            let path = fs::canonicalize(path).unwrap();
            assert!(text.contains(path.to_str().unwrap()), "{path:?}: {text}");
            assert!(text.contains("Permission denied"), "{text}");
            assert!(text.contains(next), "{next}: {text}");
        }
        assert!(stdout_of(&init).contains("The repository is registered"));
        assert_code(&run(&fx, &fx.root, &["init", "--no-hooks"]), 0);
    })
}

#[cfg(unix)]
fn files_below(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.push((path.clone(), Vec::new()));
            found.extend(files_below(&path));
        } else {
            let bytes = fs::read(&path).unwrap();
            found.push((path, bytes));
        }
    }
    found.sort();
    found
}

// Windows has the user profile, which names a home folder without a variable.
#[cfg(unix)]
#[test]
fn first_use_ac_8_no_home() {
    crate::test_process::run_test(None, || {
        let fx = repository("first-no-home");
        let before = files_below(&fx.root);
        let without_home = |home: Option<&str>, registry: Option<&str>, args: &[&str]| {
            let mut command = command(&fx, &fx.root, args);
            command.env_remove("HOME").env_remove("SCOUT_REGISTRY");
            if let Some(home) = home {
                command.env("HOME", home);
            }
            if let Some(registry) = registry {
                command.env("SCOUT_REGISTRY", registry);
            }
            command.output().expect("devscout must run")
        };
        for (home, registry) in [(None, None), (Some(""), None), (None, Some(""))] {
            for args in [&["init"][..], &["init", "--no-map"]] {
                let text = assert_code(&without_home(home, registry, args), 1);
                for word in ["HOME", "SCOUT_REGISTRY", "`devscout init`"] {
                    assert!(text.contains(word), "{word}: {text}");
                }
                assert_eq!(files_below(&fx.root), before, "{home:?} {args:?}");
            }
        }

        let registry = fx.home.join("chosen.json");
        let args = ["init", "--no-map"];
        let out = without_home(None, registry.to_str(), &args);
        let text = assert_code(&out, 0);
        assert!(text.contains("hooks: error: HOME is not set"), "{text}");
        assert!(registry.is_file());

        for home in [None, Some("")] {
            assert_code(&without_home(home, None, &["map"]), 0);
            assert!(!fx.root.join("repos.json").exists());
            assert!(!fx.root.join(".claude").exists());
        }
    })
}
