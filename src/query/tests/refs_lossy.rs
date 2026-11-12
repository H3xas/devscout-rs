use super::member::reads;
use super::*;

// One file's bytes that are not valid UTF-8 must not hide that file's own rows:
// the source-line cache decodes the bytes it reads lossily, so a row whose token
// survives still shows its line, with U+FFFD where a byte could not decode.

const CONSUMER: &str = "Books/Consumer.cs";
const LEDGER: &str = "Books/Ledger.cs";
const WIDGET: &str = "Books/Widget.cs";

fn name_row(name: &str, kind: &str, file: &str, line: usize, owner: &str) -> graph::GraphName {
    graph::GraphName {
        name: name.into(),
        kind: kind.into(),
        file: file.into(),
        line,
        owner: owner.into(),
    }
}

/// `Ledger` declares `Post`; `Widget` is a second type the same consumer file
/// references. The consumer file is written as raw bytes by each test.
fn lossy_graph() -> graph::Graph {
    let mut g = make_graph(
        vec![
            def(
                "App.Books.Ledger",
                "Ledger",
                "App.Books",
                "class",
                LEDGER,
                3,
            ),
            def(
                "App.Books.Widget",
                "Widget",
                "App.Books",
                "class",
                WIDGET,
                3,
            ),
        ],
        vec![
            reads(uses_member(CONSUMER, 1, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 2, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 3, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 4, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 5, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 6, "App.Books.Ledger", LEDGER), "Post"),
            reads(uses_member(CONSUMER, 7, "App.Books.Ledger", LEDGER), "Post"),
            uses_type(CONSUMER, 1, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 2, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 3, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 4, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 5, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 8, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 9, "App.Books.Widget", WIDGET),
            uses_type(CONSUMER, 10, "App.Books.Widget", WIDGET),
        ],
    );
    g.names = vec![
        name_row("Ledger", "class", LEDGER, 3, ""),
        name_row("Post", "method", LEDGER, 5, "App.Books.Ledger"),
    ];
    g
}

fn lossy_root(body: &[u8]) -> crate::test_process::TestPath {
    let root = temp_repo_root("refs-lossy");
    write_manifest_fixture(&root, &[LEDGER, WIDGET, CONSUMER]);
    fs::create_dir_all(root.join("Books")).expect("fixture dir");
    fs::write(root.join(CONSUMER), body).expect("fixture file");
    root
}

fn member_rows(index: &GraphIndex, query: &str) -> Vec<InboundRow> {
    match build_refs_model(
        index,
        query,
        false,
        DEFAULT_CAP,
        INBOUND_CAP,
        OUTBOUND_CAP,
        false,
    ) {
        RefsResult::Members(models) => models[0].inbound.uses_member.rows.clone(),
        other => panic!("expected Members, got {other:?}"),
    }
}

fn type_rows(index: &GraphIndex, query: &str) -> Vec<InboundRow> {
    match build_refs_model(
        index,
        query,
        false,
        DEFAULT_CAP,
        INBOUND_CAP,
        OUTBOUND_CAP,
        false,
    ) {
        RefsResult::Resolved(model) => model.inbound.uses_type.rows,
        other => panic!("expected Resolved, got {other:?}"),
    }
}

fn row_lines(rows: &[InboundRow]) -> Vec<usize> {
    rows.iter().map(|r| r.line).collect()
}

#[test]
fn refs_lossy_ac_1_invalid_bytes_beside_the_token_keep_the_row_and_its_siblings() {
    crate::test_process::run_test(None, || {
        let body: &[u8] =
            b"Ledger.Post(1);\nLedger.Post(\xff\xfe2);\nLedger.Post(3);\nWidget.Hold(\xff\xfe);\n";
        let root = lossy_root(body);
        let graph = lossy_graph();
        let index = load_graph_index(&graph, &root);

        let rows = member_rows(&index, "Post");
        assert_eq!(
            row_lines(&rows),
            vec![1, 2, 3],
            "the undecodable line and both valid siblings must stay"
        );
        assert_eq!(rows[1].file, CONSUMER);
        assert_eq!(rows[1].source, "Ledger.Post(\u{fffd}\u{fffd}2);");
        assert_eq!(rows[0].source, "Ledger.Post(1);");

        let types = type_rows(&index, "Widget");
        let at_four = types.iter().find(|r| r.line == 4).expect("row at line 4");
        assert_eq!(at_four.file, CONSUMER);
        assert_eq!(at_four.source, "Widget.Hold(\u{fffd}\u{fffd});");
    })
}

#[test]
fn refs_lossy_ac_1_truncated_and_adjacent_sequences_render_one_replacement_each() {
    crate::test_process::run_test(None, || {
        let body: &[u8] = b"Ledger.Post(\xe2\x82);\nLedger.Post(\xff\xfe);\nLedger.Post(\xc3\xa9\xff);\nLedger.Post(4);\nLedger.Post\xffEx(5);\n";
        let root = lossy_root(body);
        let graph = lossy_graph();
        let index = load_graph_index(&graph, &root);

        let rows = member_rows(&index, "Post");
        assert_eq!(row_lines(&rows), vec![1, 2, 3, 4, 5]);
        assert_eq!(
            rows[0].source, "Ledger.Post(\u{fffd});",
            "a truncated three-byte sequence is one replacement"
        );
        assert_eq!(
            rows[1].source, "Ledger.Post(\u{fffd}\u{fffd});",
            "two bad lead bytes are two replacements"
        );
        assert_eq!(
            rows[2].source, "Ledger.Post(\u{e9}\u{fffd});",
            "valid non-ASCII text beside a bad byte stays intact"
        );
        assert_eq!(
            rows[4].source, "Ledger.Post\u{fffd}Ex(5);",
            "a replacement character is a token boundary, so the bad byte sits outside Post"
        );
    })
}

#[test]
fn refs_lossy_ac_3_valid_utf8_keeps_every_line_policy() {
    crate::test_process::run_test(None, || {
        let mut long = String::from("Ledger.Post(7);");
        long.push_str(&"x".repeat(200));
        let body = format!(
        "\u{feff}Ledger.Post(1);\n\u{feff}Ledger.Post(2);\nLedger.Post(3);\r\n \t Ledger.Post(4); \u{0b}\u{0c}\n\u{a0}Ledger.Post(5);\nLedger.PostEx(6);\n{long}\n\nWidget.\tHold(9);\nWidget.Hold(10);"
    );
        let root = lossy_root(body.as_bytes());
        let graph = lossy_graph();
        let index = load_graph_index(&graph, &root);

        let rows = member_rows(&index, "Post");
        assert_eq!(
            row_lines(&rows),
            vec![1, 2, 3, 4, 5, 7],
            "line 6 names PostEx only, so the whole-token check still drops it"
        );
        assert_eq!(rows[0].source, "Ledger.Post(1);", "first-line BOM removed");
        assert_eq!(
            rows[1].source, "\u{feff}Ledger.Post(2);",
            "a BOM on a later line is not the first-line BOM"
        );
        assert_eq!(rows[2].source, "Ledger.Post(3);", "CRLF trimmed");
        assert_eq!(
            rows[3].source, "Ledger.Post(4);",
            "the explicit trim set still applies"
        );
        assert_eq!(
            rows[4].source, "\u{a0}Ledger.Post(5);",
            "a no-break space is outside the trim set"
        );
        assert_eq!(
            rows[5].source.encode_utf16().count(),
            120,
            "a long line still clips to the source column"
        );
        assert!(rows[5].source.starts_with("Ledger.Post(7);xxx"));

        let types = type_rows(&index, "Widget");
        assert_eq!(row_lines(&types), vec![1, 2, 3, 4, 5, 8, 9, 10]);
        assert_eq!(types[5].source, "", "a blank line has no source");
        assert_eq!(
            types[6].source, "Widget. Hold(9);",
            "an interior tab still collapses to one space"
        );
        assert_eq!(
            types[7].source, "Widget.Hold(10);",
            "a last line with no final newline is still a line"
        );
    })
}

#[test]
fn refs_lossy_ac_3_missing_files_and_out_of_range_lines_keep_previous_behavior() {
    crate::test_process::run_test(None, || {
        let body: &[u8] = b"Ledger.Post(1);\n";
        let root = lossy_root(body);
        let mut g = lossy_graph();
        g.edges.push(reads(
            uses_member("Books/Missing.cs", 5, "App.Books.Ledger", LEDGER),
            "Post",
        ));
        g.edges
            .push(uses_type("Books/Missing.cs", 5, "App.Books.Widget", WIDGET));
        g.edges
            .push(uses_type(CONSUMER, 0, "App.Books.Widget", WIDGET));
        g.edges
            .push(uses_type(CONSUMER, 99, "App.Books.Widget", WIDGET));
        g.edges
            .push(uses_type("Books/Empty.cs", 1, "App.Books.Widget", WIDGET));
        fs::write(root.join("Books/Empty.cs"), b"").expect("empty fixture file");
        let index = load_graph_index(&g, &root);

        let rows = member_rows(&index, "Post");
        assert_eq!(
            row_lines(&rows),
            vec![1],
            "an edge whose file cannot be read keeps no verified member row"
        );

        let types = type_rows(&index, "Widget");
        let missing = types
            .iter()
            .find(|r| r.file == "Books/Missing.cs")
            .expect("an unreadable file still has its row");
        assert_eq!(missing.source, "");
        let empty = types
            .iter()
            .find(|r| r.file == "Books/Empty.cs")
            .expect("an empty file still has its row");
        assert_eq!(empty.source, "");
        for line in [0, 99] {
            let row = types
                .iter()
                .find(|r| r.file == CONSUMER && r.line == line)
                .expect("an out-of-range line still has its row");
            assert_eq!(row.source, "");
        }
    })
}
