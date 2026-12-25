//! Integration test for `devscout audit --semantic` over the base/interface
//! DIRECTION fixture (`fixtures/csharp-direction`).
//!
//! The fixture probes every shape where the compiler's answer to "which type
//! declares this member" runs along an `inherits` edge: inherited, overridden
//! and hidden members through derived, base-typed, `this.` and `base.`
//! receivers; interface-typed receivers over implicit and explicit
//! implementations and over a base interface; static members named through a
//! bare, qualified or generic derived type; declared-type-versus-initializer
//! locals, fields and properties; and the accessibility shapes the resolver
//! cannot yet see. `oracle/refs.jsonl` and `oracle/units.jsonl` are committed,
//! Roslyn-derived ground truth (`tools/scout-semantic` over `Direction.sln`,
//! never invoked here); this file only checks that `devscout`'s own graph
//! still scores against them exactly as documented.
//!
//! Same flow and isolation as tests/semantic_audit.rs: copy the fixture's
//! `src` into an isolated repo dir, `init --no-hooks --no-map`, `map src`,
//! then `audit --semantic`, every command through the COMPILED BINARY with
//! HOME/SCOUT_REGISTRY/SCOUT_CONTENT_DB pointed at a fresh temp dir.

mod test_process;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-semantic-direction-{prefix}")))
        .canonicalize()
        .expect("canonicalize temp dir")
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/csharp-direction")
}

/// Recursive copy of `src` into `dst`, skipping any directory named `bin` or
/// `obj` -- the same exclusion CI's `rsync -a --exclude bin --exclude obj`
/// applies when it stages an isolated copy of the fixture for indexing.
fn copy_tree_skip_build_output(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dest dir");
    for entry in fs::read_dir(src).expect("read source dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        let file_type = entry.file_type().expect("entry file type");
        if file_type.is_dir() {
            if name == "bin" || name == "obj" {
                continue;
            }
            copy_tree_skip_build_output(&entry.path(), &dst.join(&name));
        } else if file_type.is_file() {
            fs::copy(entry.path(), dst.join(&name)).expect("copy fixture file");
        }
    }
}

struct Fixture {
    repo: test_process::TestPath,
    home: test_process::TestPath,
}

impl Fixture {
    fn build(prefix: &str) -> Fixture {
        let base = temp_dir(prefix);
        let repo = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&repo).expect("create repo dir");
        fs::create_dir_all(&home).expect("create home dir");

        copy_tree_skip_build_output(&fixture_root().join("src"), &repo.join("src"));

        let fx = Fixture { repo, home };
        let init = fx.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = fx.run(&["map", "src"]);
        assert!(map.status.success(), "map failed: {map:?}");
        fx
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .expect("devscout must run")
    }
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout is utf-8")
}

fn refs_path() -> PathBuf {
    fixture_root().join("oracle/refs.jsonl")
}

fn units_path() -> PathBuf {
    fixture_root().join("oracle/units.jsonl")
}

fn expected_path() -> PathBuf {
    fixture_root().join("expected.json")
}

#[test]
fn audit_scores_the_direction_fixture_against_the_committed_oracle_snapshot() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("score");
        let refs = refs_path();
        let units = units_path();
        let out = fx.run(&[
            "audit",
            "--semantic",
            refs.to_str().unwrap(),
            "--units",
            units.to_str().unwrap(),
            "--json",
        ]);
        assert!(out.status.success(), "audit --json failed: {out:?}");
        let stdout = stdout_of(&out);
        let v: serde_json::Value = serde_json::from_str(stdout.trim()).expect("valid JSON");

        // The remaining wrong-target shape is an internal new method hiding
        // a public base method, which the public-only receiver walk skips.
        // The same-arity overload split across base and derived by parameter
        // type now selects the base's int overload for Same(1).
        // Everything else the compiler decides along an `inherits` edge --
        // inherited, overridden and hidden members through derived, base-typed,
        // `this.` and `base.` receivers, interface members through interface,
        // implementing-class and base-interface receivers, static members
        // through bare, qualified and generic derived type names -- scores as a
        // true positive. So does `this.Stamp()` inside a class that derives from
        // a base declaring Stamp AND explicitly implements an interface's Stamp:
        // the explicit implementation is no member of the class itself, so the
        // call reaches the base's public Stamp.
        assert_eq!(v["tiers"]["precise"]["edges"], 60, "{stdout}");
        assert_eq!(v["tiers"]["precise"]["tp"], 59, "{stdout}");
        assert_eq!(v["tiers"]["precise"]["fp"], 1, "{stdout}");
        assert!(
            v["tiers"]["ext"].is_null() && v["tiers"]["guess"].is_null(),
            "the fixture has no extension methods and every receiver resolves in-graph, so no \
         heuristic tier emits: {stdout}"
        );
        // Six oracle records earn no edge at all, every one outside this
        // fixture's question: four bare unqualified calls (unrecorded, and
        // excluded from recall's denominator, which counts `access` records
        // only), one cast receiver `((IContract)x).Fulfil()` (untyped), and one
        // `internal override` (invisible to a non-`this` receiver). Recall's own
        // three misses over its 62 sites are the two no-edge access records plus
        // the false-positive site above, whose edge names the wrong type.
        let recall_all = v["recall"]["all"].as_f64().expect("recall.all is a number");
        assert!(recall_all >= 0.9, "recall.all = {recall_all}: {stdout}");
        assert_eq!(v["structural"]["impossible"], 0, "{stdout}");
        assert_eq!(v["units"]["failed"], 0, "{stdout}");
    })
}

#[test]
fn audit_assert_passes_the_direction_fixture_thresholds() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("assert");
        let refs = refs_path();
        let units = units_path();
        let expected = expected_path();
        let passing = fx.run(&[
            "audit",
            "--semantic",
            refs.to_str().unwrap(),
            "--units",
            units.to_str().unwrap(),
            "--assert",
            expected.to_str().unwrap(),
        ]);
        assert_eq!(
            passing.status.code(),
            Some(0),
            "the fixture must pass its own thresholds today: {passing:?}"
        );
        let stdout = stdout_of(&passing);
        assert!(
            stdout.contains("devscout audit --semantic"),
            "the report is printed on stdout even with --assert: {stdout}"
        );
    })
}

/// The remaining internal new hide must reach the CLI's wrong-target output.
#[test]
fn fp_sites_writes_the_one_precise_wrong_target_row_with_bound_and_expected() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("fpsites");
        let refs = refs_path();
        let units = units_path();
        let rows = fx.repo.join("fp-sites.jsonl");
        let out = fx.run(&[
            "audit",
            "--semantic",
            refs.to_str().unwrap(),
            "--units",
            units.to_str().unwrap(),
            "--fp-sites",
            rows.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "audit --fp-sites failed: {out:?}");

        let written = fs::read_to_string(&rows).expect("read the fp-sites rows");
        let parsed: Vec<serde_json::Value> = written
            .lines()
            .map(|l| serde_json::from_str(l).expect("each row is valid JSON"))
            .collect();
        let wrong_target: Vec<&serde_json::Value> = parsed
            .iter()
            .filter(|r| r["tier"] == "precise" && r["class"] == "wrong-target")
            .collect();
        assert_eq!(
            wrong_target.len(),
            1,
            "the fixture's precise tier scores exactly 1 wrong-target false \
         positives (fp_wrong_target in the report above): {written}"
        );
        for row in &wrong_target {
            let bound = row["bound"].as_str().unwrap_or("");
            assert!(
                !bound.is_empty(),
                "every wrong-target row names the target the resolver bound: {row}"
            );
            let expected = row["expected"]
                .as_array()
                .expect("expected is an array of in-tree oracle targets");
            assert!(
                !expected.is_empty(),
                "every wrong-target row names the target the oracle expected: {row}"
            );
            assert_ne!(
                Some(bound),
                expected[0].as_str(),
                "a wrong-target row's bound and expected targets must differ: {row}"
            );
        }
    })
}

#[test]
fn private_member_access_ac_4_direction_private_shadow_binds_root() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("private-shadow");
        let graph: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(fx.repo.join(".scout/graph/graph.json")).unwrap(),
        )
        .unwrap();
        let edges: Vec<_> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                e["kind"] == "uses-member"
                    && e["from_file"] == "src/Shapes/Driver2.cs"
                    && e["from_line"] == 35
                    && e["member"] == "InheritedProp"
            })
            .collect();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0]["to"], "Fixture.Shapes.Root");
        assert!(edges[0].get("tier").is_none());
    })
}
