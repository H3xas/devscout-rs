//! Index freshness, end to end: an index is `fresh` only when the worktree
//! asking published it and the bytes it indexed still match the working tree.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::path::Path;

use fixture::{state_of, stderr_of, Fixture, BASELINE};

// Two revisions of one file with EXACTLY the same byte length, so a rewrite
// cannot be told apart by size.
const BEFORE: &str =
    "namespace App.Widgets\n{\n    public class BeforeRevision\n    {\n        public void A() { }\n    }\n}\n";
const FIRST: &str =
    "namespace App.Widgets\n{\n    public class FirstRevision\n    {\n        public void A() { }\n    }\n}\n";
const LATER: &str =
    "namespace App.Widgets\n{\n    public class LaterRevision\n    {\n        public void A() { }\n    }\n}\n";

fn restore_mtime(path: &Path, when: std::time::SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open for mtime restore")
        .set_modified(when)
        .expect("restore mtime");
}

/// A fixture whose revision file was already dirty when `map` indexed it.
fn mapped_with_a_dirty_revision(prefix: &str) -> (Fixture, std::time::SystemTime) {
    let mut files = BASELINE.to_vec();
    files.push(("src/Rev.cs", BEFORE));
    let (fx, _sha) = Fixture::mapped(prefix, &files);
    // Rewrite to the first revision and re-map, so the index describes bytes
    // that already differ from HEAD before the second edit lands.
    fx.write("src/Rev.cs", FIRST);
    let map = fx.run(&["map", "."]);
    assert!(map.status.success(), "map failed: {map:?}");
    let when = fs::metadata(fx.root.join("src/Rev.cs"))
        .unwrap()
        .modified()
        .unwrap();
    (fx, when)
}

#[test]
fn index_freshness_ac_1_a_second_edit_of_an_already_dirty_file_is_stale() {
    crate::test_process::run_test(None, || {
        let (fx, when) = mapped_with_a_dirty_revision("ac1");
        let path = fx.root.join("src/Rev.cs");
        let before = fs::read(&path).unwrap().len();

        fx.write("src/Rev.cs", LATER);
        assert_eq!(
            fs::read(&path).unwrap().len(),
            before,
            "the second edit must keep the file's size for this to mean anything"
        );
        restore_mtime(&path, when);

        for verb in [
            ["refs", "FirstRevision"],
            ["read", "FirstRevision"],
            ["impact", "src/Rev.cs"],
            ["tests", "FirstRevision"],
        ] {
            let mut args: Vec<&str> = verb.to_vec();
            args.push("--json");
            let out = fx.run(&args);
            assert_eq!(
                state_of(&out),
                "stale",
                "{verb:?} must not certify bytes it never indexed: {out:?}"
            );
            assert!(
                fixture::freshness_of(&out)["changedFiles"]
                    .as_u64()
                    .unwrap()
                    >= 1,
                "{verb:?} must count the rewritten file: {out:?}"
            );
        }

        let refs = fx.run(&["refs", "FirstRevision"]);
        let stderr = stderr_of(&refs);
        assert!(
            stderr.starts_with("devscout: index for repo is stale (indexed at "),
            "{stderr:?}"
        );
        assert!(
            stderr.contains("; 1 changed files) — rebuild with devscout map\n"),
            "{stderr:?}"
        );
    })
}

#[test]
fn index_freshness_ac_1_an_unchanged_dirty_file_stays_fresh() {
    crate::test_process::run_test(None, || {
        let (fx, _when) = mapped_with_a_dirty_revision("ac1-control");
        let out = fx.run(&["refs", "FirstRevision", "--json"]);
        assert_eq!(state_of(&out), "fresh", "{out:?}");
        assert_eq!(stderr_of(&out), "");
    })
}

#[test]
fn index_freshness_ac_2_another_worktrees_index_is_unknown() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push(("src/Rev.cs", FIRST));
        let (fx, _sha) = Fixture::mapped("ac2", &files);
        let linked = fx.add_worktree("linked");

        let from_linked = fx.run_in(&linked, &["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&from_linked), "unknown", "{from_linked:?}");
        assert_eq!(
            fixture::freshness_of(&from_linked)["reason"]
                .as_str()
                .unwrap(),
            "other-worktree"
        );
        let stderr = stderr_of(&from_linked);
        assert!(
            stderr.contains("was built in another worktree"),
            "{stderr:?}"
        );

        // The publishing worktree keeps answering for itself.
        let from_main = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&from_main), "fresh", "{from_main:?}");

        // Once the linked worktree maps, it is the owner and the main worktree
        // reads the index as someone else's.
        let map = fx.run_in(&linked, &["map", "."]);
        assert!(map.status.success(), "map in the linked worktree: {map:?}");
        assert_eq!(
            state_of(&fx.run_in(&linked, &["refs", "IWidget", "--json"])),
            "fresh"
        );
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "unknown");

        // A worktree nested inside a mapped checkout still resolves to itself, not
        // to the outer `.scout` root.
        let nested = fx.add_worktree("dist/nested");
        let from_nested = fx.run_in(&nested, &["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&from_nested), "unknown", "{from_nested:?}");
        assert_eq!(
            fixture::freshness_of(&from_nested)["reason"]
                .as_str()
                .unwrap(),
            "other-worktree"
        );
    })
}

#[test]
fn index_freshness_ac_3_content_changes_are_stale_and_untouched_dirt_is_fresh() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac3", BASELINE);

        // A file dirty at map time that has not moved since stays fresh.
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "fresh");

        fx.write("src/IWidget.cs", "namespace App.Widgets\n{\n    public interface IWidget\n    {\n        void Render();\n        void Resize();\n    }\n}\n");
        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "stale", "an edited indexed file");
        assert_eq!(
            fixture::freshness_of(&out)["changedFiles"].as_u64(),
            Some(1)
        );

        // Restoring it to the committed bytes is a change too: the index holds the
        // edited bytes, so going back must not read as fresh.
        assert!(fx.run(&["map", "."]).status.success());
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "fresh");
        fx.write("src/IWidget.cs", "namespace App.Widgets\n{\n    public interface IWidget\n    {\n        void Render();\n    }\n}\n");
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "stale");
    })
}

#[test]
fn index_freshness_ac_3_a_restore_delete_and_rename_are_all_stale() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push((
            "src/Extra.cs",
            "namespace App.Widgets\n{\n    public class Extra { }\n}\n",
        ));
        let (fx, _sha) = Fixture::mapped("ac3-shapes", &files);

        // Rename an indexed file.
        fs::rename(fx.root.join("src/Extra.cs"), fx.root.join("src/Moved.cs")).unwrap();
        let renamed = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&renamed), "stale", "a renamed indexed file");
        assert!(
            fixture::freshness_of(&renamed)["changedFiles"]
                .as_u64()
                .unwrap()
                >= 2,
            "a rename is a deletion and an addition: {renamed:?}"
        );

        // A re-map makes the move part of the index, so deleting it afterwards is
        // the only change left.
        assert!(fx.run(&["map", "."]).status.success());
        fx.remove("src/Moved.cs");
        let deleted = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&deleted), "stale", "a deleted indexed file");

        // Restoring the deleted file's bytes makes the index current again.
        let restore = fx.run(&["map", "."]);
        assert!(restore.status.success());
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "fresh");
    })
}

#[test]
fn index_freshness_ac_3_names_with_spaces_quotes_and_non_ascii_are_counted() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push((
            "src/plain.cs",
            "namespace App.Widgets\n{\n    public class Plain { }\n}\n",
        ));
        let (fx, _sha) = Fixture::mapped("ac3-names", &files);
        let committed = fx.read("src/plain.cs");

        for name in ["src/has space.cs", "src/has\"quote.cs", "src/café.cs"] {
            fx.write(name, &committed);
        }
        let out = fx.run(&["refs", "Plain", "--json"]);
        assert_eq!(state_of(&out), "stale", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["changedFiles"].as_u64(),
            Some(3),
            "{out:?}"
        );
    })
}

#[test]
fn index_freshness_ac_3_unavailable_git_reports_git_unavailable() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac3-git", BASELINE);
        fs::write(fx.root.join(".git").join("index"), b"not an index").unwrap();

        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "unknown", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["reason"].as_str().unwrap(),
            "git-unavailable"
        );
        assert_eq!(stderr_of(&out), "", "unavailable git stays silent");
    })
}

/// Runs the binary with a `git` stand-in first on its PATH: `git status`
/// answers `answer` with exit 0, and every other Git call reaches the real Git.
/// The stand-in is on the PATH of the started binary only, never the test's.
#[cfg(unix)]
fn run_with_status_answer(fx: &Fixture, answer: &[u8], args: &[&str]) -> std::process::Output {
    use std::os::unix::fs::PermissionsExt;

    let real = std::process::Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .expect("locate git");
    let real = String::from_utf8(real.stdout).unwrap().trim().to_string();

    let shim_dir = fx.base.join("shim");
    fs::create_dir_all(&shim_dir).unwrap();
    let answer_file = fx.base.join("status-answer");
    fs::write(&answer_file, answer).unwrap();
    let shim = shim_dir.join("git");
    fs::write(
        &shim,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = \"status\" ]; then\n    cat '{}'\n    exit 0\n  fi\ndone\nexec '{real}' \"$@\"\n",
            answer_file.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!(
        "{}:{}",
        shim_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    test_process::devscout_command()
        .args(args)
        .current_dir(&fx.root)
        .env("HOME", &fx.home)
        .env("XDG_CONFIG_HOME", &fx.home)
        .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
        .env("PATH", path)
        .output()
        .expect("devscout must run")
}

/// The answer the real Git gives for the whole tree.
#[cfg(unix)]
fn status_answer(fx: &Fixture) -> Vec<u8> {
    let out = test_process::git_command()
        .args([
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ])
        .current_dir(&fx.root)
        .env("HOME", &fx.home)
        .env("XDG_CONFIG_HOME", &fx.home)
        .output()
        .expect("git status");
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

/// The real answer with one more record appended.
#[cfg(unix)]
fn status_answer_with(fx: &Fixture, record: &[u8]) -> Vec<u8> {
    let mut answer = status_answer(fx);
    answer.extend_from_slice(record);
    answer
}

/// The answer the real Git gives for the whole tree, without its last two
/// bytes: the NUL and the final letter of the last path.
#[cfg(unix)]
fn cut_status_answer(fx: &Fixture) -> Vec<u8> {
    let mut answer = status_answer(fx);
    assert!(
        answer.ends_with(b"src/WidgetImpl.cs\0"),
        "the edit is the last record: {:?}",
        String::from_utf8_lossy(&answer)
    );
    answer.truncate(answer.len() - 2);
    answer
}

#[cfg(unix)]
#[test]
fn index_freshness_ac_3_a_malformed_status_answer_is_git_unavailable() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("ac3-shim", BASELINE);
        let real_git = fixture::git(&fx.root, &["--version"]);
        assert!(real_git.starts_with("git version"));

        let out = run_with_status_answer(&fx, b"nonsense", &["refs", "IWidget", "--json"]);

        assert_eq!(state_of(&out), "unknown", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["reason"].as_str().unwrap(),
            "git-unavailable"
        );
    })
}

#[cfg(unix)]
#[test]
fn status_framing_ac_4_a_query_on_a_cut_status_answer_is_git_unavailable() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("framing-query", BASELINE);
        let committed = fx.read("src/WidgetImpl.cs");
        fx.write(
            "src/WidgetImpl.cs",
            &committed.replace("{ }", "{ int x = 1; }"),
        );
        let cut = cut_status_answer(&fx);

        let out = run_with_status_answer(&fx, &cut, &["refs", "IWidget", "--json"]);

        assert!(out.status.success(), "{out:?}");
        assert_eq!(state_of(&out), "unknown", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["reason"].as_str().unwrap(),
            "git-unavailable"
        );
        assert_eq!(stderr_of(&out), "", "unavailable git stays silent");
    })
}

#[cfg(unix)]
#[test]
fn status_framing_ac_5_a_map_on_a_cut_status_answer_publishes_no_dirty_set() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("framing-map", BASELINE);
        let committed = fx.read("src/WidgetImpl.cs");
        fx.write(
            "src/WidgetImpl.cs",
            &committed.replace("{ }", "{ int x = 1; }"),
        );
        let cut = cut_status_answer(&fx);

        let map = run_with_status_answer(&fx, &cut, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        fx.write("src/WidgetImpl.cs", &committed);

        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "unknown", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["reason"].as_str().unwrap(),
            "no-index-state"
        );
    })
}

#[cfg(unix)]
#[test]
fn non_utf8_status_ac_3_a_query_ignores_an_irrelevant_non_utf8_record() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("non-utf8-query", BASELINE);

        let answer = status_answer_with(&fx, b"?? docs/caf\xe9.txt\0");
        let out = run_with_status_answer(&fx, &answer, &["refs", "IWidget", "--json"]);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(state_of(&out), "fresh", "{out:?}");
        assert_eq!(stderr_of(&out), "", "an ignored record stays silent");

        let committed = fx.read("src/WidgetImpl.cs");
        fx.write(
            "src/WidgetImpl.cs",
            &committed.replace("{ }", "{ int x = 1; }"),
        );
        let answer = status_answer_with(&fx, b"?? docs/caf\xe9.txt\0");
        let out = run_with_status_answer(&fx, &answer, &["refs", "IWidget", "--json"]);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(state_of(&out), "stale", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["changedFiles"].as_u64(),
            Some(1),
            "{out:?}"
        );
    })
}

#[cfg(unix)]
#[test]
fn non_utf8_status_ac_4_a_query_keeps_unknown_for_an_unsupported_configuration_record() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("non-utf8-relevant", BASELINE);
        for record in [&b"?? src/caf\xe9.csproj\0"[..], b" D src/caf\xe9.csproj\0"] {
            let answer = status_answer_with(&fx, record);
            let out = run_with_status_answer(&fx, &answer, &["refs", "IWidget", "--json"]);
            assert!(out.status.success(), "{out:?}");
            assert_eq!(state_of(&out), "unknown", "{record:?}: {out:?}");
            assert_eq!(
                fixture::freshness_of(&out)["reason"].as_str().unwrap(),
                "git-unavailable"
            );
            assert_eq!(stderr_of(&out), "", "an unavailable read stays silent");
        }
    })
}

#[cfg(unix)]
#[test]
fn non_utf8_status_ac_5_map_keeps_its_dirty_set_past_an_irrelevant_non_utf8_record() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("non-utf8-map", BASELINE);
        let committed = fx.read("src/WidgetImpl.cs");
        fx.write(
            "src/WidgetImpl.cs",
            &committed.replace("{ }", "{ int x = 1; }"),
        );
        let answer = status_answer_with(&fx, b"?? docs/caf\xe9.txt\0");

        let map = run_with_status_answer(&fx, &answer, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        fx.write("src/WidgetImpl.cs", &committed);

        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "stale", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["changedFiles"].as_u64(),
            Some(1),
            "{out:?}"
        );
    })
}

#[cfg(unix)]
#[test]
fn non_utf8_status_ac_6_map_publishes_no_dirty_set_past_an_unsupported_configuration_record() {
    crate::test_process::run_test(None, || {
        let (fx, _sha) = Fixture::mapped("non-utf8-map-relevant", BASELINE);
        let committed = fx.read("src/WidgetImpl.cs");
        fx.write(
            "src/WidgetImpl.cs",
            &committed.replace("{ }", "{ int x = 1; }"),
        );
        let answer = status_answer_with(&fx, b"?? src/caf\xe9.csproj\0");

        let map = run_with_status_answer(&fx, &answer, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        fx.write("src/WidgetImpl.cs", &committed);

        let out = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&out), "unknown", "{out:?}");
        assert_eq!(
            fixture::freshness_of(&out)["reason"].as_str().unwrap(),
            "no-index-state"
        );
    })
}

#[test]
fn index_freshness_ac_4_new_relevant_files_and_configuration_inputs() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push((
            "App.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n",
        ));
        let (fx, _sha) = Fixture::mapped("ac4", &files);
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "fresh");

        // A new file the walk would index.
        fx.write(
            "src/New.cs",
            "namespace App.Widgets\n{\n    public class New { }\n}\n",
        );
        let added = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(state_of(&added), "stale", "a new indexed file");
        assert_eq!(
            fixture::freshness_of(&added)["changedFiles"].as_u64(),
            Some(1)
        );

        // A new file the walk would not index.
        assert!(fx.run(&["map", "."]).status.success());
        fx.write("notes.txt", "not indexed\n");
        fx.write(
            "bin/Generated.cs",
            "namespace App.Widgets\n{\n    public class Generated { }\n}\n",
        );
        assert_eq!(
            state_of(&fx.run(&["refs", "IWidget", "--json"])),
            "fresh",
            "a text file and a file under a skipped directory are not indexed"
        );

        // A configuration input, edited.
        assert!(fx.run(&["map", "."]).status.success());
        fx.write("App.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup></Project>\n");
        assert_eq!(
            state_of(&fx.run(&["refs", "IWidget", "--json"])),
            "stale",
            "an edited csproj is a change even though no walked file moved"
        );
    })
}

#[test]
fn index_freshness_ac_4_a_scoped_map_watches_only_its_own_configuration() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push((
            "Directory.Build.props",
            "<Project><PropertyGroup></PropertyGroup></Project>\n",
        ));
        files.push(("tooling/Cargo.toml", "[package]\nname = \"tooling\"\n"));
        let (fx, _sha) = Fixture::mapped("ac4-scoped", &files);

        let scoped = fx.run(&["map", "src"]);
        assert!(scoped.status.success(), "{scoped:?}");

        // The root props file is an ancestor input of a `src` scope.
        fx.write(
            "Directory.Build.props",
            "<Project><PropertyGroup><X>1</X></PropertyGroup></Project>\n",
        );
        assert_eq!(
            state_of(&fx.run(&["refs", "IWidget", "--json"])),
            "stale",
            "the ancestor props file is an input of a scoped map"
        );

        // A `Cargo.toml` outside the scope is not: crate discovery scans scope
        // only.
        assert!(fx.run(&["map", "src"]).status.success());
        fx.write("tooling/Cargo.toml", "[package]\nname = \"tooling2\"\n");
        assert_eq!(
            state_of(&fx.run(&["refs", "IWidget", "--json"])),
            "fresh",
            "crate discovery never reads an ancestor manifest"
        );
    })
}

#[test]
fn index_freshness_ac_4_a_cargo_manifest_inside_scope_is_a_configuration_input() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push(("Cargo.toml", "[package]\nname = \"fixture\"\n"));
        let (fx, _sha) = Fixture::mapped("ac4-cargo", &files);
        fx.write(
            "Cargo.toml",
            "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
        );
        assert_eq!(state_of(&fx.run(&["refs", "IWidget", "--json"])), "stale");
    })
}

#[test]
fn index_freshness_ac_5_reuse_is_keyed_on_the_bytes_indexed() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push(("src/Rev.cs", BEFORE));
        let (fx, _sha) = Fixture::mapped("ac5", &files);
        let path = fx.root.join("src/Rev.cs");
        let when = fs::metadata(&path).unwrap().modified().unwrap();

        fx.write("src/Rev.cs", FIRST);
        restore_mtime(&path, when);

        for mtime_reuse in [None, Some("1")] {
            let mut cmd = test_process::devscout_command();
            cmd.args(["map", "."])
                .current_dir(&fx.root)
                .env("HOME", &fx.home)
                .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
                .env("SCOUT_CONTENT_DB", fx.home.join("content.db"));
            if let Some(v) = mtime_reuse {
                cmd.env("SCOUT_MTIME_REUSE", v);
            }
            let out = cmd.output().expect("map must run");
            assert!(out.status.success(), "{out:?}");
            let graph = fx.read_abs(&fx.graph_path());
            assert!(
            graph.contains("FirstRevision"),
            "a same-path, same-mtime, different-bytes change must be re-extracted (SCOUT_MTIME_REUSE={mtime_reuse:?})"
        );
        }

        // The recorded digest is of the bytes that were extracted.
        let digests: serde_json::Value =
            serde_json::from_str(&fx.read_abs(&fx.digests_path())).unwrap();
        let recorded = digests["files"]["src/Rev.cs"].as_str().unwrap();
        let expected = {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(fs::read(&path).unwrap());
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(recorded, expected);
    })
}

#[test]
fn index_freshness_ac_5_a_second_worktree_reuses_nothing_and_carries_nothing() {
    crate::test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push((
            "src/MainOnly.cs",
            "namespace App.Widgets\n{\n    public class MainOnly { }\n}\n",
        ));
        let (fx, _sha) = Fixture::mapped("ac5-worktree", &files);
        let linked = fx.add_worktree("linked");

        // Give the linked worktree a file the main one does not have, so the main
        // manifest has an entry the linked run must not carry forward.
        fx.write(
            "src/MainOnly.cs",
            "namespace App.Widgets\n{\n    public class MainOnly { public void A() { } }\n}\n",
        );
        assert!(fx.run(&["map", "."]).status.success());

        let map = fx.run_in(&linked, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        assert_eq!(
            state_of(&fx.run_in(&linked, &["refs", "IWidget", "--json"])),
            "fresh",
            "the worktree that just mapped answers for itself"
        );

        // The old generation is gone from the shared graph directory.
        let shared = fs::read_dir(fx.root.join(".git").join("scout").join("graph"))
            .expect("shared graph dir");
        for entry in shared.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(
                !name.contains("v33"),
                "a superseded generation must be deleted: {name}"
            );
        }
    })
}

fn nested_worktree(fx: &Fixture, branch: bool) -> test_process::TestPath {
    let nested = fx.root.join("worktrees/nested");
    let mut args = vec!["worktree", "add"];
    if branch {
        args.extend(["-b", "nested"]);
    } else {
        args.push("--detach");
    }
    args.extend([nested.to_str().unwrap(), "HEAD"]);
    fixture::git(&fx.root, &args);
    nested
}

#[test]
fn nested_worktree_root_ac_2_outer_maps_and_scopes_exclude_linked_sources() {
    crate::test_process::run_test(None, || {
        for branch in [false, true] {
            let (fx, _) = Fixture::mapped("nested-walk", BASELINE);
            let nested = nested_worktree(&fx, branch);
            fs::write(
                nested.join("src/NestedOnly.cs"),
                "public class NestedOnly {}\n",
            )
            .unwrap();
            for scope in [".", "worktrees", "worktrees/nested", "worktrees/nested/src"] {
                let ignored = devscout_rs::walk::Ignored::default();
                let files =
                    devscout_rs::walk::list_source_files(&fx.root, &[scope.into()], &ignored)
                        .unwrap();
                assert!(
                    !files.iter().any(|p| p.starts_with("worktrees/nested/")),
                    "{scope}: {files:?}"
                );
                let out = fx.run(&["map", scope]);
                assert!(out.status.success(), "{scope}: {out:?}");
                for path in [
                    fx.root.join(".git/scout/manifest.json"),
                    fx.graph_path(),
                    fx.digests_path(),
                ] {
                    let text = fx.read_abs(&path);
                    assert!(!text.contains("NestedOnly"), "{}: {text}", path.display());
                    if scope == "." {
                        assert!(
                            text.contains("src/IWidget.cs"),
                            "{}: {text}",
                            path.display()
                        );
                    }
                }
            }
            let files = devscout_rs::walk::list_source_files(
                &nested,
                &[".".into()],
                &devscout_rs::walk::Ignored::default(),
            )
            .unwrap();
            assert!(files.contains(&"src/NestedOnly.cs".into()));
        }
    })
}

#[test]
fn nested_worktree_root_ac_3_nested_mapping_takes_ownership_and_stays_fresh() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("nested-owner", BASELINE);
        let nested = nested_worktree(&fx, false);
        fs::write(
            nested.join("src/NestedOnly.cs"),
            "public class NestedOnly {}\n",
        )
        .unwrap();
        assert!(!nested.join(".scout").exists());
        let before = fx.run_in(&nested, &["refs", "IWidget", "--json"]);
        assert_eq!(fixture::freshness_of(&before)["reason"], "other-worktree");
        assert!(stderr_of(&before).contains("another worktree"));
        let map = fx.run_in(&nested, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        assert!(fx
            .read_abs(&fx.digests_path())
            .contains("src/NestedOnly.cs"));
        for args in [
            vec!["read", "NestedOnly", "--json"],
            vec!["refs", "IWidget", "--json"],
            vec!["impact", "src/NestedOnly.cs", "--json"],
            vec!["tests", "NestedOnly", "--json"],
        ] {
            let out = fx.run_in(&nested, &args);
            assert_eq!(state_of(&out), "fresh", "{out:?}");
            assert!(!stderr_of(&out).contains("devscout: index"));
        }
        let plain = fx.run_in(&nested, &["read", "NestedOnly"]);
        assert!(fixture::stdout_of(&plain).contains("public class NestedOnly"));
        assert_eq!(stderr_of(&plain), "");
        let outer = fx.run(&["refs", "IWidget", "--json"]);
        assert_eq!(fixture::freshness_of(&outer)["reason"], "other-worktree");
        assert!(stderr_of(&outer).contains("another worktree"));
    })
}

#[test]
fn nested_worktree_root_ac_1_cli_entry_paths_choose_the_nested_root() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("nested-cli", BASELINE);
        let nested = nested_worktree(&fx, true);
        assert!(fx.run_in(&nested, &["map", "."]).status.success());
        let source = nested.join("src/IWidget.cs");
        let expected = fx.run_in(&nested, &["impact", "src/IWidget.cs", "--json"]);
        assert_eq!(state_of(&expected), "fresh");
        for (cwd, args) in [
            (nested.join("src"), vec!["impact", "IWidget.cs", "--json"]),
            (
                fx.base.clone(),
                vec![
                    "-C",
                    nested.to_str().unwrap(),
                    "impact",
                    "src/IWidget.cs",
                    "--json",
                ],
            ),
        ] {
            let actual = fx.run_in(&cwd, &args);
            assert_eq!(
                fixture::stdout_of(&actual),
                fixture::stdout_of(&expected),
                "{args:?}"
            );
            assert_eq!(stderr_of(&actual), "");
        }
        let outside = fx.run_in(&fx.base, &["impact", source.to_str().unwrap(), "--json"]);
        let mut outside_answer: serde_json::Value =
            serde_json::from_slice(&outside.stdout).unwrap();
        let mut expected_answer: serde_json::Value =
            serde_json::from_slice(&expected.stdout).unwrap();
        assert_eq!(outside_answer["freshness"]["reason"], "other-worktree");
        outside_answer.as_object_mut().unwrap().remove("freshness");
        expected_answer.as_object_mut().unwrap().remove("freshness");
        assert_eq!(outside_answer, expected_answer);
        assert_eq!(stderr_of(&outside), "");
        let cwd_wins = fx.run(&["impact", source.to_str().unwrap(), "--json"]);
        assert_eq!(fixture::freshness_of(&cwd_wins)["reason"], "other-worktree");
        for arg in ["IWidget", "missing/IWidget.cs"] {
            assert_eq!(fx.run_in(&fx.base, &["impact", arg]).status.code(), Some(1));
        }
    })
}

#[test]
fn nested_worktree_root_ac_1_resolver_preserves_nearer_initialization_and_fallback() {
    crate::test_process::run_test(None, || {
        use devscout_rs::repo::resolve_root;
        let (fx, _) = Fixture::mapped("nested-resolver", BASELINE);
        let nested = nested_worktree(&fx, false);
        assert_eq!(
            resolve_root(&nested.join("src/IWidget.cs")),
            Some(nested.as_path().to_path_buf())
        );
        fs::create_dir_all(nested.join("src/.scout")).unwrap();
        assert_eq!(
            resolve_root(&nested.join("src/IWidget.cs")),
            Some(nested.as_path().join("src"))
        );
        fs::write(nested.join(".git"), "gitdir: /missing/git/metadata\n").unwrap();
        assert_eq!(resolve_root(&nested), Some(fx.root.as_path().to_path_buf()));
        let plain = fx.base.join("plain");
        fs::create_dir_all(plain.join(".scout")).unwrap();
        fs::write(plain.join("File.ts"), "export class Plain {}\n").unwrap();
        assert_eq!(
            resolve_root(&plain.join("File.ts")),
            Some(plain.as_path().to_path_buf())
        );
    })
}

#[test]
fn nested_worktree_root_ac_5_submodule_retains_outer_selection_and_traversal() {
    crate::test_process::run_test(None, || {
        use devscout_rs::repo::{git_common_dir, resolve_root};
        let (fx, _) = Fixture::mapped("nested-submodule", BASELINE);
        let source = Fixture::empty("submodule-source");
        source.write("src/SubmoduleOnly.cs", "public class SubmoduleOnly {}\n");
        source.commit_all("initial source");
        fixture::git(
            &fx.root,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                source.root.to_str().unwrap(),
                "modules/sub",
            ],
        );
        fx.commit_all("add submodule");
        let sub = fx.root.join("modules/sub");
        assert_ne!(git_common_dir(&fx.root), git_common_dir(&sub));
        assert_eq!(
            resolve_root(&sub.join("src/SubmoduleOnly.cs")),
            Some(fx.root.as_path().to_path_buf())
        );
        assert!(fx.run(&["map", "."]).status.success());
        assert!(fx
            .read_abs(&fx.digests_path())
            .contains("modules/sub/src/SubmoduleOnly.cs"));
        let out = fx.run_in(&sub, &["read", "SubmoduleOnly", "--json"]);
        assert_eq!(fixture::freshness_of(&out)["reason"], "other-worktree");
        assert!(fixture::stdout_of(&out).contains("modules/sub/src/SubmoduleOnly.cs"));
        fs::create_dir_all(sub.join(".scout")).unwrap();
        assert_eq!(
            resolve_root(&sub.join("src/SubmoduleOnly.cs")),
            Some(sub.as_path().to_path_buf())
        );
        assert!(fx.run_in(&sub, &["map", "."]).status.success());
        let out = fx.run_in(&sub, &["read", "SubmoduleOnly", "--json"]);
        assert_eq!(state_of(&out), "fresh", "{out:?}");
        assert!(!fixture::stdout_of(&out).contains("modules/sub/src/"));
    })
}
