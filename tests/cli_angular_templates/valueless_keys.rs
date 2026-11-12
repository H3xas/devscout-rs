use super::*;
use serde_json::json;

const KEYS_TS: &str = "src/app/valueless-keys.component.ts";
const KEYS_HTML: &str = "src/app/valueless-keys.component.html";
const INLINE_OFFSET: u64 = 26;

fn components() -> [(&'static str, &'static str, u64); 2] {
    [
        ("ValuelessKeys", KEYS_HTML, 0),
        ("ValuelessInline", KEYS_TS, INLINE_OFFSET),
    ]
}

fn assert_gap(graph: &Value, file: &str, line: u64, expected: &[&str]) {
    let found: Vec<_> = graph["template_unsupported"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["file"] == file && r["line"] == line)
        .map(|r| r["reason"].as_str().unwrap())
        .collect();
    assert_eq!(found, expected, "{file}:{line}");
}

fn assert_correct_scans(fx: &Fixture) {
    let graph = fx.graph();
    for (class, file, offset) in components() {
        let to = owner(KEYS_TS, class);
        let mut expected = Vec::new();
        for (member, lines) in [
            ("cond", vec![1, 2, 3, 4, 11, 13]),
            ("extra", vec![12]),
            ("source", vec![13]),
            ("xs", vec![5, 6]),
            ("a", vec![14]),
            ("i", vec![14]),
            ("value", vec![14]),
        ] {
            let sites: Vec<_> = lines
                .into_iter()
                .map(|line| site(file, line + offset))
                .collect();
            assert_eq!(edges_of(&graph, &to, member), sites, "{class}.{member}");
            assert_eq!(
                rows(&fx.refs_json(&format!("{class}.{member}"))),
                sites,
                "{class}.{member}"
            );
            expected.extend(
                sites
                    .into_iter()
                    .map(|(_, line)| (line, member.to_string())),
            );
        }
        expected.sort();
        let mut actual: Vec<_> = member_edges(&graph)
            .into_iter()
            .filter(|e| e.2 == to)
            .map(|(from, line, _, member)| {
                assert_eq!(from, file);
                (line, member)
            })
            .collect();
        actual.sort();
        assert_eq!(actual, expected, "{class}");
        for line in 1..=14 {
            assert_gap(&graph, file, line + offset, &[]);
        }
        for line in 15..=28 {
            assert_gap(&graph, file, line + offset, &["unparsed-expression"]);
        }
    }
}

#[test]
fn angular_valueless_key_ac_1_external_and_inline_boundaries_preserve_member_sites() {
    crate::test_process::run_test(None, || {
        assert_correct_scans(&Fixture::build("valueless-ac1"));
    })
}

#[test]
fn angular_valueless_key_ac_2_structural_numbers_keep_binding_and_action_refusals() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("valueless-ac2");
        let graph = fx.graph();
        for (class, file, offset) in components() {
            for line in 7..=10 {
                assert_gap(&graph, file, line + offset, &[]);
            }
            for line in 21..=28 {
                assert_gap(&graph, file, line + offset, &["unparsed-expression"]);
            }
            for member in ["title", "xFF", "n", "foo"] {
                assert_eq!(edges_of(&graph, &owner(KEYS_TS, class), member), []);
            }
            assert!(
                edges_of(&graph, &owner(KEYS_TS, class), "cond").contains(&site(file, 11 + offset))
            );
        }
    })
}

#[test]
fn angular_valueless_key_ac_3_let_and_alias_scope_ends_before_the_sibling() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("valueless-ac3");
        let graph = fx.graph();
        for (class, file, offset) in components() {
            for member in ["let", "trackBy", "index"] {
                assert_eq!(
                    edges_of(&graph, &owner(KEYS_TS, class), member),
                    [],
                    "{class}.{member}"
                );
            }
            for member in ["a", "i", "value"] {
                assert_eq!(
                    rows(&fx.refs_json(&format!("{class}.{member}"))),
                    [site(file, 14 + offset)]
                );
            }
            assert_eq!(
                edges_of(&graph, &owner(KEYS_TS, class), "xs"),
                [site(file, 5 + offset), site(file, 6 + offset)]
            );
        }
    })
}

#[test]
fn angular_valueless_key_ac_4_refused_declarations_keep_no_partial_member_edges() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("valueless-ac4");
        let graph = fx.graph();
        for (class, file, offset) in components() {
            for line in 15..=20 {
                assert_gap(&graph, file, line + offset, &["unparsed-expression"]);
                assert!(!member_edges(&graph)
                    .iter()
                    .any(|e| e.2 == owner(KEYS_TS, class) && e.1 == line + offset));
            }
        }
    })
}

#[test]
fn angular_valueless_key_ac_5_a_different_build_replaces_stale_inline_and_external_scans() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("valueless-ac5");
        let sources: Vec<_> = [KEYS_HTML, KEYS_TS]
            .into_iter()
            .map(|file| fs::read(fx.repo.join(file)).unwrap())
            .collect();
        let generation = devscout_rs::graph::fragment_generation();
        let dir = fx.repo.join(".scout/graph");
        let paths = [
            dir.join(format!("fragments-v{generation}.json")),
            dir.join(format!("fragments-index-v{generation}.json")),
        ];
        let mut pair = paths.each_ref().map(|path| read_json(path));
        let current_identity = pair[0]["build_identity"].as_str().unwrap().to_string();
        assert_eq!(pair[1]["build_identity"], current_identity);
        let old_identity = if current_identity == "a".repeat(64) {
            "b".repeat(64)
        } else {
            "a".repeat(64)
        };
        let stale_scan = |offset| {
            json!({
                "reads": [{"name": "let", "line": 5 + offset}, {"name": "let", "line": 6 + offset}],
                "gaps": (1..=4).chain(7..=10).map(|line| json!({"line": line + offset, "reason": "unparsed-expression"})).collect::<Vec<_>>(),
            })
        };
        let stale = stale_scan(0);
        let fragment = &mut pair[0]["entries"][KEYS_HTML]["fragment"];
        assert_eq!(fragment["html"], 1);
        fragment["reads"] = stale["reads"].clone();
        fragment["gaps"] = stale["gaps"].clone();
        let components = pair[0]["entries"][KEYS_TS]["fragment"]["components"]
            .as_array_mut()
            .unwrap();
        let mut planted = 0;
        for component in components {
            if component["name"] == "ValuelessInline" {
                component["inline"] = stale_scan(INLINE_OFFSET);
                planted += 1;
            }
        }
        assert_eq!(planted, 1);
        for (value, path) in pair.iter_mut().zip(&paths) {
            value["build_identity"] = json!(old_identity);
            write_json(path, value);
        }
        let stale_pair = paths.each_ref().map(|path| read_json(path));
        assert_eq!(stale_pair, pair);
        let rebuilt = fx.expect_ok(&["map", "."]);
        assert!(rebuilt.contains("graph rebuilt"), "{rebuilt}");
        assert_correct_scans(&fx);
        for (before, path) in pair.iter().zip(&paths) {
            let after = read_json(path);
            assert_eq!(after["build_identity"], current_identity);
            for field in ["owner", "payload"] {
                assert_eq!(after[field], before[field], "{field}");
            }
            assert_eq!(
                after["entries"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .collect::<Vec<_>>(),
                before["entries"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .collect::<Vec<_>>()
            );
        }
        let clean_pair = paths.each_ref().map(|path| fs::read(path).unwrap());
        let graph = fx.graph();
        let warm = fx.expect_ok(&["map", "."]);
        assert!(warm.contains("graph unchanged"), "{warm}");
        assert_eq!(fx.graph(), graph);
        assert_eq!(
            paths.each_ref().map(|path| fs::read(path).unwrap()),
            clean_pair
        );
        assert_eq!(
            [KEYS_HTML, KEYS_TS]
                .map(|file| fs::read(fx.repo.join(file)).unwrap())
                .to_vec(),
            sources
        );
    })
}
