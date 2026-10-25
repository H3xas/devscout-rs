use super::*;

const ENTITY_TS: &str = "src/app/entity-forms.component.ts";
const ENTITY_HTML: &str = "src/app/entity-forms.component.html";

/// `(file, line, source)` of every inbound `uses-member` row of a member answer.
fn inbound(answer: &Value) -> Vec<(String, u64, String)> {
    answer["members"][0]["inbound"]["uses-member"]["rows"]
        .as_array()
        .expect("uses-member rows")
        .iter()
        .map(|r| {
            (
                r["file"].as_str().unwrap().to_string(),
                r["line"].as_u64().unwrap(),
                r["source"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[test]
fn angular_entity_decoding_ac_2_external_forms_take_the_encoded_reads() {
    let fx = Fixture::build("entity-ac2-external");
    let graph = fx.graph();
    let forms = owner(ENTITY_TS, "EntityForms");
    for (member, lines) in [
        ("entityFirst", vec![1, 3, 5, 6, 8]),
        ("entityReady", vec![1, 3, 4, 5, 9]),
        ("entityCaption", vec![1, 2, 6]),
        ("entityDraft", vec![4]),
        ("entityPick", vec![3]),
        ("entityResult", vec![7]),
        ("entityLimit", vec![7]),
    ] {
        let expected: Vec<(String, u64)> = lines
            .into_iter()
            .map(|line| site(ENTITY_HTML, line))
            .collect();
        assert_eq!(edges_of(&graph, &forms, member), expected, "{member}");
    }
    assert!(
        !member_edges(&graph)
            .iter()
            .any(|e| e.2 == forms && e.1 == 5 && e.3 == "entityLimit"),
        "the structural local still hides a member of the same name"
    );
    for member in ["entityFirst", "entityCaption"] {
        let repo_rows = inbound(&fx.refs_json(&format!("EntityForms.{member}")));
        assert!(
            repo_rows.iter().all(|(file, _, _)| file == ENTITY_HTML),
            "{member}"
        );
    }
}

#[test]
fn angular_entity_decoding_ac_2_inline_literal_forms_take_the_encoded_reads() {
    let fx = Fixture::build("entity-ac2-inline");
    let graph = fx.graph();
    let forms: [(&str, u64, &[&str]); 3] = [
        (
            "EntitySingle",
            20,
            &["entityCaption", "entityFirst", "entityReady"],
        ),
        (
            "EntityDouble",
            30,
            &["entityCaption", "entityFirst", "entityReady"],
        ),
        ("EntityBacktick", 41, &["entityCaption", "entityFirst"]),
    ];
    for (class, line, members) in forms {
        for member in members {
            assert_eq!(
                edges_of(&graph, &owner(ENTITY_TS, class), member),
                [site(ENTITY_TS, line)],
                "{class}.{member}"
            );
        }
    }
    assert_eq!(
        edges_of(&graph, &owner(ENTITY_TS, "EntityBacktick"), "entityLimit"),
        [site(ENTITY_TS, 41), site(ENTITY_TS, 42)],
        "an encoded newline keeps the next token on its own line, at the same read"
    );
    assert_eq!(
        edges_of(&graph, &owner(ENTITY_TS, "EntityBacktick"), "entityResult"),
        [site(ENTITY_TS, 42)]
    );
    assert_eq!(
        rows(&fx.refs_json("EntityDouble.entityCaption")),
        [site(ENTITY_TS, 30)]
    );
}

#[test]
fn angular_entity_decoding_ac_3_rows_keep_the_physical_line_and_the_raw_source() {
    let fx = Fixture::build("entity-ac3-lines");
    let first = inbound(&fx.refs_json("EntityForms.entityFirst"));
    assert_eq!(
        first.iter().map(|(_, line, _)| *line).collect::<Vec<_>>(),
        [1, 3, 5, 6, 8],
        "the shortened references and the multibyte text move no line"
    );
    let carried = first
        .iter()
        .find(|(_, line, _)| *line == 8)
        .expect("the first half of the split binding");
    assert!(
        carried.2.contains("&#38;&#38;"),
        "the row carries the original encoded source: {}",
        carried.2
    );
    let ready = inbound(&fx.refs_json("EntityForms.entityReady"));
    assert_eq!(
        ready.iter().map(|(_, line, _)| *line).collect::<Vec<_>>(),
        [1, 3, 4, 5, 9],
        "a literal newline moves the second half to the next physical line"
    );
    let second = ready
        .iter()
        .find(|(_, line, _)| *line == 9)
        .expect("the second half of the split binding");
    assert!(
        second.2.contains("entityReady&#10;"),
        "an encoded newline stays content: {}",
        second.2
    );
    assert_eq!(
        rows(&fx.refs_json("EntityBacktick.entityResult")),
        [site(ENTITY_TS, 42)],
        "an inline template keeps its file offsets"
    );
}
