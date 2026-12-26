use super::*;
use devscout_rs::enclosing::{enclosing, Answer};

struct Form {
    label: String,
    source: String,
    qualifier: &'static str,
    depth: usize,
    typescript: bool,
}

fn forms() -> Vec<Form> {
    let mut forms = Vec::new();
    for (label, method) in [
        ("ordinary", "KEY() {}"),
        ("async", "async KEY() {}"),
        ("generator", "*KEY() {}"),
        ("async generator", "async *KEY() {}"),
        ("getter", "get KEY() {}"),
        ("setter", "set KEY(value) {}"),
    ] {
        for (owner, source, qualifier, depth) in [
            ("object", "const handlers = {\nMETHOD\n};", "handlers", 0),
            ("instance", "class Box {\nMETHOD\n}", "Box", 1),
            ("static", "class Box {\nstatic METHOD\n}", "Box", 1),
        ] {
            forms.push(Form {
                label: format!("{owner} {label}"),
                source: source.replace("METHOD", method),
                qualifier,
                depth,
                typescript: false,
            });
        }
    }
    for (label, source, qualifier) in [
        ("interface", "interface Shape {\nKEY(): void;\n}", "Shape"),
        ("type literal", "type Shape = {\nKEY(): void;\n};", "Shape"),
        ("overload", "class Box {\nKEY(): void;\n}", "Box"),
        ("ambient", "declare class Box {\nKEY(): void;\n}", "Box"),
        (
            "abstract",
            "abstract class Box {\nabstract KEY(): void;\n}",
            "Box",
        ),
        ("decorated", "class Box {\n@decorate KEY() {}\n}", "Box"),
        ("generic", "class Box {\nKEY<T>(value: T) {}\n}", "Box"),
        ("optional", "interface Shape {\nKEY?(): void;\n}", "Shape"),
        ("accessible", "class Box {\nprotected KEY() {}\n}", "Box"),
    ] {
        forms.push(Form {
            label: label.to_string(),
            source: source.to_string(),
            qualifier,
            depth: 1,
            typescript: true,
        });
    }
    forms
}

fn method(answer: &Answer) -> &devscout_rs::enclosing::Row {
    answer
        .rows
        .iter()
        .find(|row| matches!(row.kind, "method" | "constructor"))
        .expect("method or constructor row")
}

fn matrix(keys: &[(&str, &str)]) {
    for extension in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
        for form in forms() {
            if form.typescript && !matches!(extension, "ts" | "mts" | "cts" | "tsx") {
                continue;
            }
            for (key, expected) in keys {
                for newline in ["\n", "\r\n"] {
                    let source = form.source.replace("KEY", key).replace('\n', newline);
                    let answer = enclosing(&format!("keys.{extension}"), &source, 2).unwrap();
                    let label = format!("{} {extension} {key} {newline:?}", form.label);
                    assert!(!answer.parse_errors, "{label}");
                    let row = method(&answer);
                    assert_eq!(
                        row.name,
                        format!("{}.{expected}", form.qualifier),
                        "{label}"
                    );
                    assert_eq!(
                        (row.start_line, row.end_line, row.depth),
                        (2, 2, form.depth),
                        "{label}"
                    );
                }
            }
        }
    }
}

#[test]
fn enclosing_method_names_ac_1_quoted_form_and_extension_matrix() {
    crate::test_process::run_test(None, || {
        matrix(&[
            ("'onSubmit'", "onSubmit"),
            ("\"onSubmit\"", "onSubmit"),
            (r"'a\u0062'", "ab"),
            (r#""a\u0062""#, "ab"),
            ("constructor", "constructor"),
            ("'constructor'", "constructor"),
            ("\"constructor\"", "constructor"),
        ]);
    })
}

#[test]
fn enclosing_method_names_ac_3_computed_form_and_extension_matrix() {
    crate::test_process::run_test(None, || {
        matrix(&[
            ("['foo']", "foo"),
            (r#"["a\u0062"]"#, "ab"),
            ("[1]", "1"),
            ("[ /* before */ 'foo' /* after */ ]", "foo"),
            ("[ /* before */ 0x10 /* after */ ]", "0x10"),
            ("[0x10]", "0x10"),
            ("[1.5]", "1.5"),
            ("[1e2]", "1e2"),
            ("[1_000]", "1_000"),
            ("['constructor']", "constructor"),
        ]);
    })
}

/// `expected` is the decoded name, which `--json` states. A text row shows a
/// control character of it as an escape.
fn binary_name(repo: &Repo, source: &str, expected: &str) {
    let shown = expected
        .replace("\u{8}\u{c}\n\r\t\u{b}", r"\x08\x0c\n\r\t\x0b")
        .replace('\0', r"\x00");
    fs::write(repo.root.join("keys.ts"), source).unwrap();
    let json = repo.run(&["at", "keys.ts:1", "--json"], Some("at"));
    assert_eq!(json.status.code(), Some(0), "{json:?}");
    assert_eq!(stderr(&json), "");
    let name = serde_json::to_string(expected).unwrap();
    assert_eq!(stdout(&json), format!(
        "{{\"schema_version\":1,\"file\":\"keys.ts\",\"line\":1,\"chain\":[{{\"kind\":\"method\",\"name\":{name},\"startLine\":1,\"endLine\":{},\"depth\":0}}],\"parseErrors\":false,\"outcome\":\"hit\"}}\n",
        source.lines().count()));
    expect_rows(
        &repo.at("keys.ts:1"),
        &[&format!(
            "keys.ts:1-{} method {shown}",
            source.lines().count()
        )],
    );
}

#[test]
fn enclosing_method_names_ac_2_decoded_values_text_and_json() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[]);
        for (key, value) in [
            (r"'a\u0062'", "ab"),
            (r#""a\u0062""#, "ab"),
            (r"'a\'b'", "a'b"),
            (r#""a\"b""#, "a\"b"),
            (r"'a\\b'", "a\\b"),
            (r"'\\u0062'", "\\u0062"),
            (r"'\b\f\n\r\t\v'", "\u{8}\u{c}\n\r\t\u{b}"),
            (r"'\x61\u0062\u{63}'", "abc"),
            (r"'\uD83D\uDE00'", "😀"),
            (r"'\u{1F600}'", "😀"),
            (r"'\q\0\141\377\8\9'", "q\0aÿ89"),
            ("'a\\\nb'", "ab"),
            ("'a\\\r\nb'", "ab"),
            ("'a\\\u{2028}b'", "ab"),
            ("'a\\\u{2029}b'", "ab"),
            ("'é😀'", "é😀"),
            ("''", ""),
            ("\"\"", ""),
            ("['']", ""),
        ] {
            binary_name(
                &repo,
                &format!("const préfixe = {{ {key}() {{}} }};"),
                &format!("préfixe.{value}"),
            );
        }
    })
}

#[test]
fn enclosing_method_names_ac_4_other_expressions_keep_raw_names() {
    crate::test_process::run_test(None, || {
        matrix(&[
            ("[key]", "[key]"),
            ("[obj.key]", "[obj.key]"),
            ("[makeKey()]", "[makeKey()]"),
            ("['f' + 'oo']", "['f' + 'oo']"),
            ("[1 + 1]", "[1 + 1]"),
            ("[-1]", "[-1]"),
            ("[('foo')]", "[('foo')]"),
            ("[`foo`]", "[`foo`]"),
            ("[true]", "[true]"),
            ("[1n]", "[1n]"),
            ("[0x10n]", "[0x10n]"),
        ]);
        let repo = Repo::build(&[]);
        for key in [
            "[key]",
            "[obj.key]",
            "[makeKey()]",
            "['f' + 'oo']",
            "[1 + 1]",
            "[-1]",
            "[('foo')]",
            "[`foo`]",
            "[true]",
            "[1n]",
            "[0x10n]",
        ] {
            binary_name(
                &repo,
                &format!("const handlers = {{ {key}() {{}} }};"),
                &format!("handlers.{key}"),
            );
        }
    })
}

#[test]
fn enclosing_method_names_ac_5_refusals_match_recorded_binary_baseline() {
    crate::test_process::run_test(None, || {
        let records: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/enclosing-declaration/errors/method-names.json"
        ))
        .unwrap();
        let repo = Repo::build(&[]);
        for record in records.as_array().unwrap() {
            fs::write(
                repo.root.join(record["file"].as_str().unwrap()),
                record["source"].as_str().unwrap(),
            )
            .unwrap();
            for baseline in record["outputs"].as_array().unwrap() {
                let args: Vec<&str> = baseline["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|arg| arg.as_str().unwrap())
                    .collect();
                let actual = repo.run(&args, Some("at"));
                assert_eq!(
                    actual.status.code(),
                    Some(baseline["exit"].as_i64().unwrap() as i32),
                    "{record}"
                );
                assert_eq!(
                    stdout(&actual),
                    baseline["stdout"].as_str().unwrap(),
                    "{record}"
                );
                assert_eq!(
                    stderr(&actual),
                    baseline["stderr"].as_str().unwrap(),
                    "{record}"
                );
            }
        }
    })
}

#[test]
fn enclosing_method_names_ac_6_nested_names_and_binding_controls() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[]);
        for (key, expected) in [
            (r"'a\u0062'", "Box.ab.inner"),
            ("['ab']", "Box.ab.inner"),
            ("''", "Box..inner"),
            ("['']", "Box..inner"),
        ] {
            let source = format!("class Box {{\n{key}() {{\nfunction inner() {{}}\n}}\n}}");
            let answer = enclosing("keys.ts", &source, 3).unwrap();
            assert!(!answer.parse_errors);
            let rows: Vec<_> = answer
                .rows
                .iter()
                .map(|row| {
                    (
                        row.kind,
                        row.name.as_str(),
                        row.start_line,
                        row.end_line,
                        row.depth,
                    )
                })
                .collect();
            let method_name = expected.strip_suffix(".inner").unwrap();
            assert_eq!(
                rows,
                vec![
                    ("function", expected, 3, 3, 2),
                    ("method", method_name, 2, 4, 1),
                    ("class", "Box", 1, 5, 0)
                ]
            );
            fs::write(repo.root.join("keys.ts"), &source).unwrap();
            expect_rows(
                &repo.at("keys.ts:3"),
                &[
                    &format!("keys.ts:3-3 function {expected}"),
                    &format!("keys.ts:2-4 method {method_name}"),
                    "keys.ts:1-5 class Box",
                ],
            );
            let json = repo.run(&["at", "keys.ts:3", "--json"], Some("at"));
            assert_eq!(json.status.code(), Some(0));
            assert_eq!(stderr(&json), "");
            assert_eq!(stdout(&json), format!("{{\"schema_version\":1,\"file\":\"keys.ts\",\"line\":3,\"chain\":[{{\"kind\":\"function\",\"name\":\"{expected}\",\"startLine\":3,\"endLine\":3,\"depth\":2}},{{\"kind\":\"method\",\"name\":\"{method_name}\",\"startLine\":2,\"endLine\":4,\"depth\":1}},{{\"kind\":\"class\",\"name\":\"Box\",\"startLine\":1,\"endLine\":5,\"depth\":0}}],\"parseErrors\":false,\"outcome\":\"hit\"}}\n"));
        }
        for (source, names) in [
            (
                "class Box { plain() {} #secret() {} 0x10() {} }",
                vec!["Box.plain", "Box.#secret", "Box.0x10", "Box"],
            ),
            (
                r"const handlers = { 'a\u0062': () => {}, 'c\u0064': function () {}, 'e\u0066': { 'g'() {} } };",
                vec![
                    r"handlers.a\u0062",
                    r"handlers.c\u0064",
                    r"handlers.e\u0066.g",
                ],
            ),
            (
                "const handlers = { ['pair']: () => {}, ['object']: { plain() {} } };",
                vec!["handlers.plain"],
            ),
            ("class Box { ['field'] = () => {}; }", vec!["Box"]),
            (
                r"class Box { 'a\u0062' = () => {}; }",
                vec![r"Box.a\u0062", "Box"],
            ),
            (
                "function outer() { const handlers = { 'run'() {} }; }",
                vec!["outer.handlers.run", "outer"],
            ),
        ] {
            let answer = enclosing("keys.ts", source, 1).unwrap();
            assert!(!answer.parse_errors, "{source}");
            assert_eq!(
                answer
                    .rows
                    .iter()
                    .map(|row| row.name.as_str())
                    .collect::<Vec<_>>(),
                names,
                "{source}"
            );
        }
    })
}

#[test]
fn enclosing_method_names_ac_6_binary_extensions_current_bytes_and_switch() {
    crate::test_process::run_test(None, || {
        let repo = Repo::build(&[]);
        for extension in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
            let file = format!("keys.{extension}");
            let position = format!("{file}:1");
            fs::write(
                repo.root.join(&file),
                "const handlers = { 'a\\u0062'() {} };",
            )
            .unwrap();
            let before = snapshot_dir(&repo.root);
            expect_rows(
                &repo.at(&position),
                &[&format!("{file}:1-1 method handlers.ab")],
            );
            let json = repo.run(&["at", &position, "--json"], Some("at"));
            assert_eq!(json.status.code(), Some(0));
            assert_eq!(stderr(&json), "");
            assert_eq!(stdout(&json), format!("{{\"schema_version\":1,\"file\":\"{file}\",\"line\":1,\"chain\":[{{\"kind\":\"method\",\"name\":\"handlers.ab\",\"startLine\":1,\"endLine\":1,\"depth\":0}}],\"parseErrors\":false,\"outcome\":\"hit\"}}\n"));
            assert_eq!(snapshot_dir(&repo.root), before);
            assert!(!repo.home.join("repos.json").exists());
            assert!(!repo.home.join("content.db").exists());
            fs::write(repo.root.join(&file), "const handlers = { ['next']() {} };").unwrap();
            expect_rows(
                &repo.at(&position),
                &[&format!("{file}:1-1 method handlers.next")],
            );
            expect_refusal(&repo.run(&["at", &position], None), OFF_REFUSAL);
            fs::write(repo.root.join(&file), "const value = 1;\n").unwrap();
            expect_empty(&repo.at(&position), &position);
        }
    })
}
