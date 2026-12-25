use super::*;

use crate::query::read::read_result_from_refs;
use crate::query::refs::build_refs_model_inner;

// A file whose bytes are not valid UTF-8 must still answer with the lines it
// holds: one undecodable sequence shows as U+FFFD and moves nothing else.

const WIDGET: &str = "Core/Widget.cs";
const LEDGER: &str = "Core/Ledger.cs";

fn lossy_root(label: &str, files: &[(&str, &[u8])]) -> crate::test_process::TestPath {
    let root = temp_repo_root(label);
    let names: Vec<&str> = files.iter().map(|(file, _)| *file).collect();
    write_manifest_fixture(&root, &names);
    for (rel, body) in files {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).expect("fixture dir");
        fs::write(&path, body).expect("fixture file");
    }
    root
}

#[test]
fn read_find_lossy_ac_1_the_span_keeps_its_lines_and_one_replacement_for_each_bad_sequence() {
    crate::test_process::run_test(None, || {
        let body: &[u8] = b"namespace App;\npublic class W\xffidget\n{\n    // note \xfe here\n    void Reach() {}\n}\n// tail \xfd\n";
        let root = lossy_root("read-lossy-span", &[(WIDGET, body)]);
        let mut widget = def("App.Widget", "Widget", "App", "class", WIDGET, 2);
        widget.end_line = 6;
        let built = make_graph(vec![widget], Vec::new());
        let index = load_graph_index(&built, &root);

        let ReadResult::Resolved(model) = build_read_model(&index, "Widget") else {
            panic!("Widget must resolve")
        };
        let span = model
            .span
            .expect("a readable file must keep its declaration span");
        assert_eq!(span.file, WIDGET);
        assert_eq!(span.start_line, 2, "the indexed start line must stay");
        assert_eq!(span.end_line, 6, "the indexed end line must stay");
        assert_eq!(
            span.source,
            "public class W\u{fffd}idget\n{\n    // note \u{fffd} here\n    void Reach() {}\n}",
            "the span is verbatim apart from the replacement characters"
        );
    })
}

#[test]
fn read_find_lossy_ac_2_a_hit_line_and_its_valid_sibling_keep_their_text() {
    crate::test_process::run_test(None, || {
        let body: &[u8] = b"namespace App;\npublic class Ledger\n{\n    public static void P\xffost() {}\n    public static void Post(int n) {}\n}\n";
        let root = lossy_root("read-lossy-find", &[(LEDGER, body)]);
        let mut cache = LineCache::new();

        assert_eq!(
            declaration_row(&root, LEDGER, 4, &mut cache),
            "Core/Ledger.cs:4  public static void P\u{fffd}ost() {}",
            "the hit line keeps its trimmed text with one replacement"
        );
        assert_eq!(
            declaration_row(&root, LEDGER, 5, &mut cache),
            "Core/Ledger.cs:5  public static void Post(int n) {}",
            "a valid sibling hit in the same file keeps its text"
        );
    })
}

#[test]
fn read_find_lossy_ac_3_one_answer_reads_each_file_once() {
    crate::test_process::run_test(None, || {
        let widget: &[u8] =
        b"namespace App;\npublic class Widget\n{\n    void Reach() { Ledger.Ping(); }\n}\npublic class Holder { Widget w; }\n";
        let ledger: &[u8] =
            b"namespace App;\npublic class Ledger\n{\n    public static void Ping() {}\n}\n";
        let root = lossy_root("read-lossy-reads", &[(WIDGET, widget), (LEDGER, ledger)]);
        let mut target = def("App.Widget", "Widget", "App", "class", WIDGET, 2);
        target.end_line = 5;
        let other = def("App.Ledger", "Ledger", "App", "class", LEDGER, 2);
        let edges = vec![
            uses_type(WIDGET, 4, "App.Ledger", LEDGER),
            uses_type(WIDGET, 6, "App.Widget", WIDGET),
        ];
        let built = make_graph(vec![target, other], edges);
        let index = load_graph_index(&built, &root);

        let mut find_cache = LineCache::new();
        for line in [2, 4, 6] {
            declaration_row(&root, WIDGET, line, &mut find_cache);
        }
        assert_eq!(
            find_cache.disk_reads(),
            1,
            "several find hits in one file read that file once"
        );

        let mut read_cache = LineCache::new();
        let refs = build_refs_model_inner(
            &index,
            "Widget",
            false,
            DEFAULT_CAP,
            INBOUND_CAP,
            OUTBOUND_CAP,
            false,
            true,
            &mut read_cache,
        );
        let ReadResult::Resolved(model) = read_result_from_refs(&index, refs, &mut read_cache)
        else {
            panic!("Widget must resolve")
        };
        assert!(model.span.is_some(), "the span must be built");
        assert!(
            !model.refs.inbound.uses_type.rows.is_empty(),
            "the inbound row must share the span's file"
        );
        assert_eq!(
            read_cache.disk_reads(),
            1,
            "a span whose file also holds inbound rows reads that file once"
        );

        let mut refs_cache = LineCache::new();
        let _ = build_refs_model_inner(
            &index,
            "Widget",
            true,
            DEFAULT_CAP,
            INBOUND_CAP,
            OUTBOUND_CAP,
            false,
            false,
            &mut refs_cache,
        );
        assert_eq!(
            refs_cache.disk_reads(),
            1,
            "inbound and outbound rows in one file read that file once"
        );
    })
}

#[test]
fn read_find_lossy_ac_4_valid_input_keeps_every_previous_rule() {
    crate::test_process::run_test(None, || {
        let body = "\u{feff}namespace App;\r\npublic class Widget\r\n{\r\n}\r\n";
        let root = lossy_root("read-lossy-valid", &[(WIDGET, body.as_bytes())]);
        let mut widget = def("App.Widget", "Widget", "App", "class", WIDGET, 2);
        widget.end_line = 99;
        let mut missing = def(
            "App.Missing",
            "Missing",
            "App",
            "class",
            "Core/Missing.cs",
            3,
        );
        missing.end_line = 4;
        let built = make_graph(vec![widget, missing], Vec::new());
        let index = load_graph_index(&built, &root);

        let ReadResult::Resolved(model) = build_read_model(&index, "Widget") else {
            panic!("Widget must resolve")
        };
        let span = model.span.expect("a valid file keeps its span");
        assert_eq!(
            span.source, "public class Widget\r\n{\r\n}\r\n",
            "CR stays and the end clamps to the last line"
        );
        assert_eq!(span.end_line, 5);

        let ReadResult::Resolved(absent) = build_read_model(&index, "Missing") else {
            panic!("Missing must resolve")
        };
        assert!(absent.span.is_none(), "an unreadable file yields no span");

        let mut cache = LineCache::new();
        assert_eq!(
            declaration_row(&root, WIDGET, 1, &mut cache),
            "Core/Widget.cs:1  namespace App;",
            "the first-line byte-order mark is dropped"
        );
        assert_eq!(
            declaration_row(&root, WIDGET, 99, &mut cache),
            "Core/Widget.cs:99",
            "a line past the end prints the bare location"
        );
        assert_eq!(
            declaration_row(&root, "Core/Missing.cs", 3, &mut cache),
            "Core/Missing.cs:3",
            "an unreadable file prints the bare location"
        );
    })
}
