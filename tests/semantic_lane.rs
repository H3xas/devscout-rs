//! Integration tests for the enriched-lane record: the second `map` stdout
//! line and the `stats.lane` object in `graph.json`, for every way an admitted
//! compiler-facts artifact can fail to apply and for the applied run.
//!
//! See `fixtures/csharp-enrichment/README.md`.

mod support;

use std::fs;

use serde_json::{json, Value};
use support::{candidate, confirmed_load_site, lane_line, sha1_hex, Fixture};

/// Asserts the four things every not-applied run owes: the exact lane line,
/// the exact `stats.lane` record, no `stats.semantic`, and (through
/// `Fixture::map`) exit 0.
fn assert_not_applied(stdout: &str, graph: &Value, line: &str, record: Value) {
    assert_eq!(lane_line(stdout), Some(line), "{stdout}");
    assert_eq!(stdout.lines().count(), 2, "{stdout}");
    assert!(!stdout.contains("lane: enriched"), "{stdout}");
    assert_eq!(graph["stats"]["lane"], record, "{}", graph["stats"]);
    assert!(
        graph["stats"].get("semantic").is_none(),
        "a lane that did not apply writes no semantic counters: {}",
        graph["stats"]
    );
}

/// The edges a second copy of the fixture yields with no artifact at all,
/// after `prepare` applies the same change to it.
fn no_artifact_edges(prefix: &str, prepare: impl Fn(&Fixture)) -> Value {
    let twin = Fixture::build(prefix);
    prepare(&twin);
    twin.map(&[]);
    let g = twin.graph();
    assert!(g["stats"].get("lane").is_none(), "{}", g["stats"]);
    g["edges"].clone()
}

/// Maps the fixture once with no artifact, then admits a fresh artifact that
/// confirms one ambiguous call, and maps again. Returns the applied stdout.
fn admit_fresh(fx: &Fixture, imports: Vec<Value>) -> String {
    fx.map(&[]);
    let line = fx.first_load_line();
    fx.import(&candidate(
        &fx.head(),
        imports,
        vec![confirmed_load_site(line)],
    ));
    fx.map(&[])
}

#[test]
fn a_fresh_admitted_artifact_prints_the_enriched_lane_and_records_applied() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("applied");
        let stdout = admit_fresh(&fx, vec![]);

        assert_eq!(lane_line(&stdout), Some("lane: enriched"), "{stdout}");
        assert_eq!(stdout.lines().count(), 2, "{stdout}");
        assert!(!stdout.contains("not applied"), "{stdout}");
        let g = fx.graph();
        assert_eq!(
            g["stats"]["lane"],
            json!({"state": "applied", "compilations": {"total": 1, "partial": 0}})
        );
        assert_eq!(g["stats"]["semantic"]["confirmed"], 1, "{}", g["stats"]);
        assert_eq!(g["stats"]["semantic"]["disagreements"], 1, "{}", g["stats"]);
        let text = String::from_utf8(fx.graph_bytes()).unwrap();
        let semantic_at = text.find(r#""semantic":{"#).expect("semantic key");
        let lane_at = text
            .find(r#","lane":{"state":"applied","compilations":{"total":1,"partial":0}}},"#)
            .expect("lane closes the stats object");
        assert!(semantic_at < lane_at, "lane is appended after semantic");
        assert_eq!(fx.audit_lane(), "enriched");
    })
}

#[test]
fn a_moved_head_is_reported_as_a_stale_artifact_and_leaves_the_syntax_edges() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("head-moved");
        admit_fresh(&fx, vec![]);
        fx.commit_unrelated_file();
        let stdout = fx.map(&[]);

        let g = fx.graph();
        assert_not_applied(
            &stdout,
            &g,
            "lane: syntax (enriched lane not applied: stale-artifact: source-head-mismatch)",
            json!({"state": "not-applied", "reason": "stale-artifact", "detail": "source-head-mismatch"}),
        );
        assert_eq!(
            g["edges"],
            no_artifact_edges("head-moved-twin", Fixture::commit_unrelated_file)
        );
        assert_eq!(fx.audit_lane(), "syntax");
    })
}

#[test]
fn an_untracked_file_is_reported_as_a_stale_artifact_on_a_dirty_tree() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("dirty-tree");
        admit_fresh(&fx, vec![]);
        let untracked = |f: &Fixture| fs::write(f.repo.join("notes.txt"), "notes\n").unwrap();
        untracked(&fx);
        let stdout = fx.map(&[]);

        let g = fx.graph();
        assert_not_applied(
            &stdout,
            &g,
            "lane: syntax (enriched lane not applied: stale-artifact: working-tree-dirty)",
            json!({"state": "not-applied", "reason": "stale-artifact", "detail": "working-tree-dirty"}),
        );
        assert_eq!(g["edges"], no_artifact_edges("dirty-tree-twin", untracked));
        assert_eq!(fx.audit_lane(), "syntax");
    })
}

#[cfg(unix)]
#[test]
fn non_utf8_status_ac_7_the_compiler_fact_check_counts_a_non_utf8_record_as_dirty() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("non-utf8-dirty-tree");
        admit_fresh(&fx, vec![]);
        let out = fx.run_with_status_answer(b"?? notes-\xe9.txt\0", &["map", "src"]);
        assert!(out.status.success(), "map failed: {out:?}");
        let stdout = String::from_utf8(out.stdout).expect("stdout is utf-8");

        let g = fx.graph();
        assert_not_applied(
            &stdout,
            &g,
            "lane: syntax (enriched lane not applied: stale-artifact: working-tree-dirty)",
            json!({"state": "not-applied", "reason": "stale-artifact", "detail": "working-tree-dirty"}),
        );
    })
}

#[test]
fn a_second_map_from_the_same_stale_artifact_writes_identical_bytes() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("stale-twice");
        admit_fresh(&fx, vec![]);
        fx.commit_unrelated_file();
        let first_out = fx.map(&[]);
        let first = fx.graph_bytes();
        let second_out = fx.map(&[]);
        assert_eq!(lane_line(&first_out), lane_line(&second_out));
        assert_eq!(first, fx.graph_bytes());
    })
}

const IMPORT_IDENTITY: &str = "external-file:../home/Directory.Build.props";

fn admit_with_import(fx: &Fixture) {
    let original = b"<Project><PropertyGroup /></Project>\n";
    fs::write(fx.home.join("Directory.Build.props"), original).expect("write import");
    let stdout = admit_fresh(
        fx,
        vec![json!({"identity": IMPORT_IDENTITY, "hash": sha1_hex(original)})],
    );
    assert_eq!(
        lane_line(&stdout),
        Some("lane: enriched"),
        "an artifact carrying a recorded import is admitted and applied while the import is unchanged: {stdout}"
    );
}

#[test]
fn a_changed_msbuild_import_is_reported_as_moved_imports() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("import-changed");
        admit_with_import(&fx);
        fs::write(
        fx.home.join("Directory.Build.props"),
        "<Project><PropertyGroup><LangVersion>preview</LangVersion></PropertyGroup></Project>\n",
    )
    .expect("rewrite import");
        let stdout = fx.map(&[]);

        let g = fx.graph();
        let detail = format!("import-file-changed:{IMPORT_IDENTITY}");
        assert_not_applied(
            &stdout,
            &g,
            &format!("lane: syntax (enriched lane not applied: imports-moved: {detail})"),
            json!({"state": "not-applied", "reason": "imports-moved", "detail": detail}),
        );
        assert_eq!(g["edges"], no_artifact_edges("import-changed-twin", |_| {}));
        assert_eq!(fx.audit_lane(), "syntax");
    })
}

#[test]
fn a_missing_msbuild_import_is_reported_as_moved_imports() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("import-missing");
        admit_with_import(&fx);
        fs::remove_file(fx.home.join("Directory.Build.props")).expect("remove import");
        let stdout = fx.map(&[]);

        let g = fx.graph();
        let detail = format!("import-file-missing:{IMPORT_IDENTITY}");
        assert_not_applied(
            &stdout,
            &g,
            &format!("lane: syntax (enriched lane not applied: imports-moved: {detail})"),
            json!({"state": "not-applied", "reason": "imports-moved", "detail": detail}),
        );
        assert_eq!(g["edges"], no_artifact_edges("import-missing-twin", |_| {}));
        assert_eq!(fx.audit_lane(), "syntax");
    })
}

const UNREADABLE_LINE: &str = "lane: syntax (enriched lane not applied: artifact-unreadable)";

fn unreadable_record() -> Value {
    json!({"state": "not-applied", "reason": "artifact-unreadable"})
}

/// Maps once with no artifact, lets `plant` put something unusable at the
/// artifact path, maps again and checks the unreadable lane.
fn assert_unreadable_after(prefix: &str, plant: impl Fn(&Fixture)) {
    let fx = Fixture::build(prefix);
    fx.map(&[]);
    let syntax_edges = fx.graph()["edges"].clone();
    plant(&fx);
    let stdout = fx.map(&[]);

    let g = fx.graph();
    assert_not_applied(&stdout, &g, UNREADABLE_LINE, unreadable_record());
    assert_eq!(g["edges"], syntax_edges);
    assert_eq!(fx.audit_lane(), "syntax");
}

#[test]
fn an_artifact_whose_header_does_not_parse_is_reported_unreadable() {
    crate::test_process::run_test(None, || {
        assert_unreadable_after("unreadable-header", |fx| {
            let mut wrong = candidate(&fx.head(), vec![], vec![]);
            wrong["format"] = json!("not-a-compiler-facts-artifact");
            fs::write(fx.artifact_path(), serde_json::to_vec(&wrong).unwrap()).unwrap();
        });
    })
}

#[test]
fn an_artifact_whose_body_does_not_parse_is_reported_unreadable() {
    crate::test_process::run_test(None, || {
        assert_unreadable_after("unreadable-body", |fx| {
            let line = fx.first_load_line();
            let full = serde_json::to_vec(&candidate(
                &fx.head(),
                vec![],
                vec![confirmed_load_site(line)],
            ))
            .unwrap();
            let cut = &full[..full.len() / 2];
            assert!(serde_json::from_slice::<Value>(cut).is_err());
            fs::write(fx.artifact_path(), cut).unwrap();
        });
    })
}

#[test]
fn a_directory_at_the_artifact_path_is_reported_unreadable() {
    crate::test_process::run_test(None, || {
        assert_unreadable_after("unreadable-directory", |fx| {
            fs::create_dir_all(fx.artifact_path()).unwrap();
        });
    })
}

const NO_SEMANTIC_LINE: &str = "lane: syntax (enriched lane not applied: no-semantic)";

fn no_semantic_record() -> Value {
    json!({"state": "not-applied", "reason": "no-semantic"})
}

fn without_lane(mut graph: Value) -> Value {
    graph["stats"]
        .as_object_mut()
        .expect("stats object")
        .remove("lane");
    graph
}

#[test]
fn no_semantic_over_an_enriched_graph_prints_the_no_semantic_lane() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("no-semantic-enriched");
        fx.map(&[]);
        let no_artifact_bytes = fx.graph_bytes();
        let line = fx.first_load_line();
        fx.import(&candidate(
            &fx.head(),
            vec![],
            vec![confirmed_load_site(line)],
        ));
        assert_eq!(lane_line(&fx.map(&[])), Some("lane: enriched"));

        let stdout = fx.map(&["--no-semantic"]);
        let g = fx.graph();
        assert_not_applied(&stdout, &g, NO_SEMANTIC_LINE, no_semantic_record());
        let no_artifact: Value = serde_json::from_slice(&no_artifact_bytes).unwrap();
        assert_eq!(without_lane(g.clone()), no_artifact);

        let lane_key = r#","lane":{"state":"not-applied","reason":"no-semantic"}"#;
        let text = String::from_utf8(fx.graph_bytes()).unwrap();
        assert_eq!(
            text.replacen(lane_key, "", 1).into_bytes(),
            no_artifact_bytes,
            "apart from its lane record the graph is byte-identical to the no-artifact graph"
        );
    })
}

#[test]
fn no_semantic_without_an_artifact_records_the_lane_on_every_run() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("no-semantic-absent");
        for _ in 0..2 {
            let stdout = fx.map(&["--no-semantic"]);
            assert!(stdout.contains("graph rebuilt in"), "{stdout}");
            assert_not_applied(&stdout, &fx.graph(), NO_SEMANTIC_LINE, no_semantic_record());
        }
    })
}

#[test]
fn no_semantic_never_reads_a_garbage_artifact() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("no-semantic-garbage");
        fx.map(&[]);
        fs::write(fx.artifact_path(), b"not json").unwrap();
        let stdout = fx.map(&["--no-semantic"]);
        assert_not_applied(&stdout, &fx.graph(), NO_SEMANTIC_LINE, no_semantic_record());
    })
}

#[test]
fn no_artifact_and_no_flag_keep_the_one_line_output_and_no_lane_key() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("no-artifact");
        for _ in 0..2 {
            let stdout = fx.map(&[]);
            assert_eq!(stdout.lines().count(), 1, "{stdout}");
            assert!(stdout.starts_with("mapped "), "{stdout}");
            let stats = &fx.graph()["stats"];
            assert!(stats.get("lane").is_none(), "{stats}");
            assert!(stats.get("semantic").is_none(), "{stats}");
        }
        assert_eq!(fx.audit_lane(), "syntax");
    })
}

mod test_process;

/// Sets every C# file of the fixture to a time some seconds ago.
#[cfg(unix)]
fn age_sources(fx: &Fixture, seconds: u64) {
    for file in ls_sources(fx) {
        age(&file, seconds);
    }
}

#[cfg(unix)]
fn age(file: &std::path::Path, seconds: u64) {
    let time = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    let file = fs::File::options().write(true).open(file).unwrap();
    file.set_modified(time).unwrap();
}

#[cfg(unix)]
fn ls_sources(fx: &Fixture) -> Vec<support::test_process::TestPath> {
    let out = fx.git(&["ls-files", "src/*.cs"]);
    let list = String::from_utf8(out.stdout).unwrap();
    assert!(!list.is_empty());
    list.lines().map(|rel| fx.repo.join(rel)).collect()
}

/// Fresh facts in a repository whose own filter converts each C# file.
#[cfg(unix)]
fn converting_filter(prefix: &str, prepare: impl Fn(&Fixture)) -> Fixture {
    let fx = Fixture::build(prefix);
    fs::write(fx.repo.join(".gitattributes"), "*.cs filter=x\n").unwrap();
    prepare(&fx);
    fx.git(&["config", "filter.x.clean", "cat > /dev/null; echo pointer"]);
    fx.git(&["add", "-f", "--renormalize", "."]);
    fx.git(&["add", "-f", "."]);
    age_sources(&fx, 90);
    fx.git(&["add", "."]);
    fx.git(&["commit", "-q", "-m", "filtered"]);
    let applied = admit_fresh(&fx, vec![]);
    // The first map covers more than `src`, so this one can print a line more.
    assert!(applied.contains("\nlane: enriched"), "{applied}");
    fx
}

/// The walk skips `bin` unless it is a scope of its own, and the record then
/// does not list the edit.
#[cfg(unix)]
#[test]
fn git_settings_ac_2_an_edit_that_the_record_leaves_out_sets_the_facts_aside() {
    crate::test_process::run_test(None, || {
        let fx = converting_filter("converting-filter-scope", |fx| {
            fs::create_dir(fx.repo.join("src/bin")).unwrap();
            fs::write(fx.repo.join("src/bin/Tool.cs"), "class Tool { }\n").unwrap();
        });
        let scope = &["src/bin"];
        let clean = fx.map(scope);
        assert_eq!(lane_line(&clean), Some("lane: enriched"), "{clean}");
        fs::write(fx.repo.join("src/bin/Tool.cs"), "class Edited { }\n").unwrap();
        for _ in 0..2 {
            let edited = fx.map(scope);
            assert!(edited.contains("working-tree-dirty"), "{edited}");
        }
    })
}

/// `status` compares such a file without its filter, so a touch is a hit.
#[cfg(unix)]
#[test]
fn git_settings_ac_2_a_touch_under_a_converting_filter_keeps_the_lane() {
    crate::test_process::run_test(None, || {
        let fx = converting_filter("converting-filter", |_| ());

        age_sources(&fx, 60);
        let touched = fx.map(&[]);
        assert_eq!(lane_line(&touched), Some("lane: enriched"), "{touched}");
        // That map saw a hit, so it established nothing for the next one.
        let again = fx.map(&[]);
        assert!(again.contains("working-tree-dirty"), "{again}");
        fx.git(&["status"]);
        let settled = fx.map(&[]);
        assert_eq!(lane_line(&settled), Some("lane: enriched"), "{settled}");

        // The second map reads the digest that the first one wrote for the
        // edit, and an equal digest is still no proof for the older facts.
        let edited = &ls_sources(&fx)[0];
        let text = fs::read_to_string(edited).unwrap();
        fs::write(edited, format!("{text}// edited\n")).unwrap();
        for _ in 0..2 {
            let stdout = fx.map(&[]);
            assert_eq!(
                lane_line(&stdout),
                Some(
                    "lane: syntax (enriched lane not applied: stale-artifact: working-tree-dirty)"
                ),
                "{stdout}"
            );
        }

        // Nothing proves the restored file until plain Git has compared it.
        fs::write(edited, text).unwrap();
        age_sources(&fx, 40);
        assert!(fx.map(&[]).contains("working-tree-dirty"));
        fx.git(&["status"]);
        let restored = fx.map(&[]);
        assert_eq!(lane_line(&restored), Some("lane: enriched"), "{restored}");
    })
}

/// One touch that no `map` can prove: the facts are set aside, and each answer
/// stays as it was.
#[cfg(unix)]
fn assert_a_touch_sets_the_facts_aside(fx: &Fixture, file: &str) {
    let clean = fx.map(&[]);
    assert_eq!(lane_line(&clean), Some("lane: enriched"), "{clean}");
    let answers = || {
        ["refs", "read", "impact", "tests"].map(|verb| {
            let out = fx.run(&[verb, "Factory", "--json"]);
            String::from_utf8(out.stdout).unwrap()
        })
    };
    let before = answers();
    assert!(before[0].contains(r#""freshness":{"state":"fresh"}"#));
    age(&fx.repo.join(file), 60);
    assert_eq!(answers(), before, "after the touch");
    let touched = fx.map(&[]);
    assert!(touched.contains("working-tree-dirty"), "{touched}");
    assert_eq!(answers(), before, "after the map");
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_a_touched_image_sets_the_facts_aside() {
    crate::test_process::run_test(None, || {
        let fx = converting_filter("converting-filter-image", |fx| {
            let attributes = "*.cs filter=x\n*.png filter=x\n";
            fs::write(fx.repo.join(".gitattributes"), attributes).unwrap();
            fs::write(fx.repo.join("logo.png"), [0x89, b'P', b'N', b'G']).unwrap();
            age(&fx.repo.join("logo.png"), 90);
        });
        assert_a_touch_sets_the_facts_aside(&fx, "logo.png");
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_a_touched_file_in_a_submodule_sets_the_facts_aside() {
    crate::test_process::run_test(None, || {
        let filter = ["config", "filter.x.clean", "cat > /dev/null; echo pointer"];
        let source = Fixture::build("converting-filter-inner");
        source.git(&filter);
        fs::write(source.repo.join(".gitattributes"), "Inner.cs filter=x\n").unwrap();
        fs::write(source.repo.join("Inner.cs"), "class Inner { }\n").unwrap();
        source.git(&["add", "."]);
        source.git(&["commit", "-q", "-m", "inner"]);
        let fx = converting_filter("converting-filter-submodule", |fx| {
            let from = source.repo.to_str().unwrap();
            let allow = "protocol.file.allow=always";
            fx.git(&["-c", allow, "submodule", "--quiet", "add", from, "sub"]);
            fx.git(&[&["-C", "sub"], &filter[..]].concat());
            // The checkout holds the converted text; this is the file behind it.
            fs::write(fx.repo.join("sub/Inner.cs"), "class Inner { }\n").unwrap();
            age(&fx.repo.join("sub/Inner.cs"), 90);
            fx.git(&["-C", "sub", "add", "."]);
        });
        assert_a_touch_sets_the_facts_aside(&fx, "sub/Inner.cs");
    })
}

/// Runs `map src` with a `git` that refuses the settings listing `failing`, and
/// returns stdout with the number of status starts.
#[cfg(unix)]
fn map_with_a_refusal(fx: &Fixture, failing: usize) -> (String, usize) {
    use std::os::unix::fs::PermissionsExt;
    let shim = fx.home.join("shim");
    fs::create_dir_all(&shim).unwrap();
    let (asked, status) = (fx.home.join("asked"), fx.home.join("status.ran"));
    let path = std::env::var("PATH").unwrap();
    let text = format!(
        "#!/bin/sh\nfor word; do case \"$word\" in --show-scope) echo x >> '{0}'; [ $(wc -l < '{0}') -ne {failing} ] || exit 3;; status) echo x >> '{1}';; esac; done\nPATH='{path}' exec git \"$@\"\n",
        asked.display(),
        status.display(),
    );
    fs::write(shim.join("git"), text).unwrap();
    fs::set_permissions(shim.join("git"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = support::test_process::devscout_command()
        .args(["map", "src"])
        .current_dir(&fx.repo)
        .env("HOME", &fx.home)
        .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
        .env("SCOUT_CONTENT_DB", fx.home.join("content.db"))
        .env("PATH", format!("{}:{path}", shim.display()))
        .output()
        .unwrap();
    let ran = fs::read_to_string(&status).unwrap_or_default();
    let _ = fs::remove_file(&status);
    fs::remove_file(&asked).unwrap();
    (String::from_utf8(out.stdout).unwrap(), ran.lines().count())
}

#[cfg(unix)]
const DIRTY_LANE: &str =
    "lane: syntax (enriched lane not applied: stale-artifact: working-tree-dirty)";

/// `map` asks for the settings before each status. When one answer is missing,
/// a later one that is there does not bring the facts back.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_refused_status_sets_the_facts_aside() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("refused-status");
        let applied = admit_fresh(&fx, vec![]);
        assert!(applied.contains("\nlane: enriched"), "{applied}");
        for (failing, reads) in [(1, 0), (2, 1)] {
            let (stdout, ran) = map_with_a_refusal(&fx, failing);
            assert_eq!(lane_line(&stdout), Some(DIRTY_LANE), "{failing}: {stdout}");
            assert_eq!(ran, reads, "refusal {failing}");
        }
        let again = fx.map(&[]);
        assert_eq!(lane_line(&again), Some("lane: enriched"), "{again}");
    })
}

/// The third listing is the one for the submodule. The status at the end of
/// `map` would be the fourth.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_refusal_for_a_submodule_ends_the_status_reads() {
    crate::test_process::run_test(None, || {
        let source = Fixture::build("refused-submodule-inner");
        let fx = Fixture::build("refused-submodule");
        let from = source.repo.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        fx.git(&["-c", allow, "submodule", "--quiet", "add", from, "sub"]);
        fx.git(&["commit", "-q", "-m", "submodule"]);
        let applied = admit_fresh(&fx, vec![]);
        assert!(applied.contains("\nlane: enriched"), "{applied}");
        let state = || {
            let out = fx.run(&["refs", "Config", "--json"]);
            let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
            answer["freshness"]["state"].as_str().unwrap().to_string()
        };
        assert_eq!(state(), "fresh");
        let (stdout, ran) = map_with_a_refusal(&fx, 3);
        assert_eq!(lane_line(&stdout), Some(DIRTY_LANE), "{stdout}");
        assert_eq!(ran, 2, "a status ran after the refusal");
        assert_eq!(state(), "unknown");
        let again = fx.map(&[]);
        assert_eq!(lane_line(&again), Some("lane: enriched"), "{again}");
        assert_eq!(state(), "fresh");
    })
}

/// The user's Git LFS filter runs inside a submodule too, and an extension that
/// the submodule configures does not. A script stands in for Git LFS.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_an_extension_in_a_submodule_sets_the_facts_aside() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_process::run_test(None, || {
        let source = Fixture::build("extension-inner");
        fs::write(source.repo.join(".gitattributes"), "*.cs filter=x\n").unwrap();
        source.git(&["add", "."]);
        source.git(&["commit", "-q", "-m", "inner"]);
        let fx = Fixture::build("extension-submodule");
        let from = source.repo.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        fx.git(&["-c", allow, "submodule", "--quiet", "add", from, "sub"]);
        fx.git(&["commit", "-q", "-m", "submodule"]);
        let applied = admit_fresh(&fx, vec![]);
        assert!(applied.contains("\nlane: enriched"), "{applied}");
        let script = |name: &str, body: &str| {
            let (path, ran) = (fx.home.join(name), fx.home.join(format!("{name}.ran")));
            fs::write(
                &path,
                format!("#!/bin/sh\n: > '{}'\n{body}\n", ran.display()),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            (path.to_str().unwrap().to_string(), ran)
        };
        let (extension, extension_ran) = script("extension", "exec cat");
        let find = "program=$(git config lfs.extension.x.clean)";
        let (lfs, lfs_ran) = script("lfs", &format!("{find} || exec cat\nexec \"$program\""));
        let global = fx.home.join(".gitconfig");
        fs::write(&global, format!("[filter \"x\"]\n\tclean = {lfs}\n")).unwrap();
        let touched = |mut command: support::test_process::TestCommand, seconds: u64| {
            age(&fx.repo.join("sub").join(support::CALLER_FILE), seconds);
            command
                .env("HOME", &fx.home)
                .env("XDG_CONFIG_HOME", &fx.home)
                .env("GIT_CONFIG_GLOBAL", &global)
                .output()
                .unwrap()
        };
        let map = |seconds| {
            let mut command = support::test_process::devscout_command();
            command
                .args(["map", "src"])
                .current_dir(&fx.repo)
                .env("SCOUT_REGISTRY", fx.home.join("repos.json"))
                .env("SCOUT_CONTENT_DB", fx.home.join("content.db"));
            let out = touched(command, seconds);
            (
                String::from_utf8(out.stdout).unwrap(),
                String::from_utf8(out.stderr).unwrap(),
            )
        };
        let (stdout, _) = map(100);
        assert_eq!(lane_line(&stdout), Some("lane: enriched"), "{stdout}");
        assert!(
            fs::remove_file(&lfs_ran).is_ok(),
            "the user's filter did not run"
        );
        fx.git(&["-C", "sub", "config", "lfs.extension.x.clean", &extension]);
        let mut status = support::test_process::git_command();
        status.args(["-C", "sub", "status"]).current_dir(&fx.repo);
        touched(status, 200);
        assert!(
            fs::remove_file(&extension_ran).is_ok(),
            "plain Git does not start it"
        );
        let (stdout, stderr) = map(300);
        assert!(!extension_ran.exists(), "{stdout}");
        assert_eq!(lane_line(&stdout), Some(DIRTY_LANE), "{stdout}");
        assert_eq!(
            stderr,
            "devscout map: Git ran without these settings of the repository: lfs.extension.x.clean\n"
        );
    })
}
