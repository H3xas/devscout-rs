use super::*;

pub(super) const QUOTED_TS: &str = "src/app/quoted-literals.component.ts";
pub(super) const QUOTED_HTML: &str = "src/app/quoted-literals.component.html";

pub(super) fn quoted_edges(graph: &Value) -> Vec<(String, u64, String, String)> {
    member_edges(graph)
        .into_iter()
        .filter(|e| e.2.starts_with(&format!("{QUOTED_TS}#")))
        .collect()
}

#[test]
fn angular_literal_entities_ac_3_production_contexts_and_refs() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("quoted-contexts");
        let graph = fx.graph();
        for (class, file, offset) in [
            ("QuotedExternal", QUOTED_HTML, 0),
            ("QuotedInline", QUOTED_TS, 14),
        ] {
            let to = owner(QUOTED_TS, class);
            for (member, lines) in [
                ("qTerm", vec![1]),
                ("qPage", vec![1]),
                ("qCaption", vec![2, 3, 5, 6, 13]),
                ("qSave", vec![3]),
                ("qValue", vec![4]),
                ("qAfter", vec![14]),
            ] {
                let expected: Vec<_> = lines.iter().map(|line| site(file, line + offset)).collect();
                assert_eq!(edges_of(&graph, &to, member), expected, "{class}.{member}");
                let seed = format!("{class}.{member}");
                let answer = fx.refs_json(&seed);
                assert_eq!(rows(&answer), expected, "{seed}");
                let text = fx.expect_ok(&["refs", &seed]);
                let source = fs::read_to_string(fx.repo.join(file)).unwrap();
                for line in lines {
                    let raw = source.lines().nth((line + offset - 1) as usize).unwrap();
                    assert!(text.contains(raw.trim()), "{seed}: {text}");
                    let row = answer["members"][0]["inbound"]["uses-member"]["rows"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|r| r["line"] == line + offset)
                        .unwrap();
                    assert_eq!(row["source"].as_str().unwrap().trim(), raw.trim());
                    assert!(
                        text.contains(&format!("{file}:{}", line + offset)),
                        "{text}"
                    );
                }
            }
        }
        let source = fs::read_to_string(fx.repo.join(QUOTED_TS)).unwrap();
        for class in ["QuotedSingle", "QuotedDouble"] {
            let class_line = source
                .lines()
                .position(|l| l.contains(&format!("class {class}")))
                .unwrap();
            let line = class_line as u64;
            for member in ["qCaption", "qSave", "qValue"] {
                assert_eq!(
                    edges_of(&graph, &owner(QUOTED_TS, class), member),
                    [site(QUOTED_TS, line)]
                );
            }
        }
    })
}

#[test]
fn angular_literal_entities_ac_4_key_identity_and_true_refusals() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::build("quoted-keys");
        let graph = fx.graph();
        for (class, file, offset) in [
            ("QuotedExternal", QUOTED_HTML, 0),
            ("QuotedInline", QUOTED_TS, 14),
        ] {
            assert_eq!(
                edges_of(&graph, &owner(QUOTED_TS, class), "a&b"),
                [site(file, 7 + offset), site(file, 8 + offset)]
            );
            let reasons: Vec<_> = graph["template_unsupported"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| {
                    r["file"] == file
                        && (file == QUOTED_HTML || (23..=26).contains(&r["line"].as_u64().unwrap()))
                })
                .map(|r| (r["line"].as_u64().unwrap(), r["reason"].as_str().unwrap()))
                .collect();
            assert_eq!(
                reasons,
                [
                    (9 + offset, "unknown-member"),
                    (10 + offset, "unparsed-expression"),
                    (11 + offset, "unparsed-expression"),
                    (12 + offset, "unparsed-expression")
                ]
            );
        }
    })
}
