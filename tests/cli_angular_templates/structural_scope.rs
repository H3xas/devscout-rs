use super::*;
use serde_json::json;

fn expected_sites(file: &str, offset: u64, member: &str) -> Vec<(String, u64)> {
    let lines: &[u64] = match member {
        "title" => &[1, 4, 5, 7, 9, 10],
        "item" => &[2, 3, 10],
        "items" => &[8],
        "save" | "$event" => &[5],
        _ => &[],
    };
    lines.iter().map(|line| site(file, line + offset)).collect()
}

fn assert_scopes(fx: &Fixture) {
    let graph = fx.graph();
    assert!(graph
        .get("template_unsupported")
        .is_none_or(|rows| rows.as_array().unwrap().is_empty()));
    for (file, class, offset) in [
        ("external.ts", "ExternalPresent", 0),
        ("external.ts", "ExternalAbsent", 0),
        ("inline.ts", "InlinePresent", 1),
        ("inline.ts", "InlineAbsent", 12),
    ] {
        let from = if file == "external.ts" {
            "view.html"
        } else {
            file
        };
        for member in ["title", "item", "items", "save", "$event"] {
            let expected = expected_sites(from, offset, member);
            assert_eq!(
                edges_of(&graph, &owner(file, class), member),
                expected,
                "{class}.{member}"
            );
            assert_eq!(
                rows(&fx.refs_json(&format!("{class}.{member}"))),
                expected,
                "refs {class}.{member}"
            );
        }
        for local in ["ref", "hidden"] {
            assert!(edges_of(&graph, &owner(file, class), local).is_empty());
        }
    }
}

#[test]
fn angular_expression_scope_ac_6_external_inline_owners_and_lines() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::of("angular-expression-scope", "expression-scope");
        assert_scopes(&fx);
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
        assert_scopes(&fx);
    })
}

#[test]
fn angular_expression_scope_ac_6_prior_build_cold_warm_and_source_edits() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::of("angular-expression-scope", "expression-cache");
        let original = fx.graph();
        let directory = fx.repo.join(".scout/graph");
        let generation = devscout_rs::graph::fragment_generation();
        let cache = directory.join(format!("fragments-v{generation}.json"));
        let index = directory.join(format!("fragments-index-v{generation}.json"));
        let mut payload = read_json(&cache);
        let mut keys = read_json(&index);
        let identity = payload["build_identity"].clone();
        let entries = payload["entries"].clone();
        payload["entries"]["view.html"]["fragment"]["reads"] = json!([]);
        let mut planted = 0;
        for component in payload["entries"]["inline.ts"]["fragment"]["components"]
            .as_array_mut()
            .unwrap()
        {
            assert!(!component["inline"]["reads"].as_array().unwrap().is_empty());
            component["inline"]["reads"] = json!([]);
            planted += 1;
        }
        assert_eq!(planted, 2);
        assert_ne!(payload["entries"]["view.html"], entries["view.html"]);
        assert_ne!(payload["entries"]["inline.ts"], entries["inline.ts"]);
        for (file, entry) in payload["entries"].as_object().unwrap() {
            assert_eq!(entry["mtime"], entries[file]["mtime"]);
            assert_eq!(entry["mtime"], keys["entries"][file]);
        }
        payload["build_identity"] = json!("0".repeat(64));
        keys["build_identity"] = json!("0".repeat(64));
        assert_ne!(identity, payload["build_identity"]);
        write_json(&cache, &payload);
        write_json(&index, &keys);
        assert!(fx.expect_ok(&["map", "."]).contains("graph rebuilt"));
        assert_scopes(&fx);
        assert_eq!(fx.graph()["edges"], original["edges"]);
        assert_eq!(read_json(&cache)["entries"], entries);
        for path in [&cache, &index] {
            assert_eq!(read_json(path)["build_identity"], identity);
        }
        let pair: Vec<_> = [&cache, &index]
            .into_iter()
            .map(|p| {
                (
                    fs::read(p).unwrap(),
                    fs::metadata(p).unwrap().modified().unwrap(),
                )
            })
            .collect();
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
        assert_scopes(&fx);
        for (path, (bytes, time)) in [&cache, &index].into_iter().zip(pair) {
            assert_eq!(fs::read(path).unwrap(), bytes);
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), time);
        }
        for file in ["view.html", "inline.ts"] {
            let path = fx.repo.join(file);
            let text = fs::read_to_string(&path).unwrap();
            fs::write(
                path,
                text.replace("{{title}} {{item}}", "{{items}} {{item}}"),
            )
            .unwrap();
        }
        assert!(fx.expect_ok(&["map", "."]).contains("graph rebuilt"));
        for (file, class, offset) in [
            ("external.ts", "ExternalPresent", 0),
            ("inline.ts", "InlinePresent", 1),
        ] {
            let from = if offset == 0 { "view.html" } else { file };
            assert_eq!(
                edges_of(&fx.graph(), &owner(file, class), "items"),
                [site(from, 8 + offset), site(from, 10 + offset)]
            );
            assert_eq!(
                rows(&fx.refs_json(&format!("{class}.items"))),
                [site(from, 8 + offset), site(from, 10 + offset)]
            );
        }
        assert!(fx
            .graph()
            .get("template_unsupported")
            .is_none_or(|rows| rows.as_array().unwrap().is_empty()));
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
    })
}

#[test]
#[ignore = "requires the provisioned pinned compiler and runs the live shared oracle"]
fn angular_expression_scope_ac_4_live_shared_check() {
    crate::test_process::run_test(None, || {
        let status = test_process::clean_command("node")
            .args(["bench/angular-scope/check.mjs", "--check"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("run the shared Angular oracle");
        assert!(status.success(), "shared Angular oracle failed: {status}");
    })
}
