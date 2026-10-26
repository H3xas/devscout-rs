use super::{expect_empty, expect_rows, snapshot_dir, stderr, stdout, Repo};
use std::fs;

#[derive(Clone)]
struct Row {
    kind: &'static str,
    name: String,
    start: usize,
    end: usize,
    depth: usize,
}

fn row(kind: &'static str, name: &str, start: usize, end: usize, depth: usize) -> Row {
    Row {
        kind,
        name: name.to_string(),
        start,
        end,
        depth,
    }
}

fn check(repo: &Repo, file: &str, line: usize, rows: &[Row]) {
    let position = format!("{file}:{line}");
    let text = repo.at(&position);
    if rows.is_empty() {
        expect_empty(&text, &position);
    } else {
        let expected: Vec<String> = rows
            .iter()
            .map(|r| format!("{file}:{}-{} {} {}", r.start, r.end, r.kind, r.name))
            .collect();
        expect_rows(
            &text,
            &expected.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
    let json = repo.run(&["at", &position, "--json"], Some("at"));
    assert_eq!(
        json.status.code(),
        Some(if rows.is_empty() { 3 } else { 0 }),
        "{position}: {json:?}"
    );
    assert_eq!(stderr(&json), "");
    let chain = rows
        .iter()
        .map(|r| {
            format!(
                "{{\"kind\":\"{}\",\"name\":\"{}\",\"startLine\":{},\"endLine\":{},\"depth\":{}}}",
                r.kind, r.name, r.start, r.end, r.depth
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(stdout(&json), format!(
        "{{\"schema_version\":1,\"file\":\"{file}\",\"line\":{line},\"chain\":[{chain}],\"parseErrors\":false,\"outcome\":\"{}\"}}\n",
        if rows.is_empty() { "zero-hit" } else { "hit" }
    ), "{position}");
}

fn path(ext: &str, target: &str) -> String {
    format!(
        "{}/decorator-{target}.{ext}",
        if ext == "js" {
            "javascript"
        } else {
            "typescript"
        }
    )
}

fn with_endings(repo: &Repo, file: &str, check: impl Fn()) {
    let content = fs::read_to_string(repo.root.join(file)).unwrap();
    for bytes in [content.clone(), content.replace('\n', "\r\n")] {
        fs::write(repo.root.join(file), bytes).unwrap();
        check();
    }
}

fn classes(ext: &str) {
    let file = path(ext, "classes");
    let repo = Repo::build(&[&file]);
    let starts = [
        2, 14, 26, 38, 50, 62, 74, 86, 99, 111, 123, 135, 146, 158, 170, 182, 195, 207, 219, 231,
        242, 254, 266, 278, 291, 303, 315, 327,
    ];
    let ends = [
        11, 23, 35, 47, 59, 71, 83, 95, 107, 119, 131, 143, 155, 167, 179, 191, 203, 215, 227, 239,
        251, 263, 275, 287, 299, 311, 323, 335,
    ];
    with_endings(&repo, &file, || {
        for (index, (&start, &end)) in starts.iter().zip(&ends).enumerate() {
            let shape = index / 4;
            let name = if shape >= 5 {
                "default".to_string()
            } else {
                format!("Class{shape}_{}", index % 4)
            };
            let target = row("class", &name, start, end, 0);
            check(&repo, &file, index * 12 + 1, &[]);
            for line in start..=end {
                check(&repo, &file, line, std::slice::from_ref(&target));
            }
            check(&repo, &file, end + 1, &[]);
        }
    });
    assert!(!repo.root.join(".scout").exists());
}

const MEMBER_STARTS: [usize; 32] = [
    3, 17, 31, 45, 59, 73, 87, 101, 115, 129, 143, 157, 171, 185, 199, 213, 227, 241, 255, 269,
    283, 297, 311, 325, 339, 353, 367, 381, 395, 409, 423, 437,
];
const MEMBER_ENDS: [usize; 32] = [
    13, 27, 41, 55, 67, 81, 95, 109, 123, 137, 151, 165, 181, 195, 209, 223, 237, 251, 265, 279,
    293, 307, 321, 335, 349, 363, 377, 391, 405, 419, 433, 447,
];

fn member_rows(index: usize) -> Vec<Row> {
    let shape = index / 4;
    let name = format!(
        "Members.{}{}",
        ["method", "scalar", "unset", "arrow", "function", "object", "access", "access"][shape],
        index % 4
    );
    vec![
        row(
            [
                "method", "property", "property", "arrow", "function", "property", "method",
                "method",
            ][shape],
            &name,
            MEMBER_STARTS[index],
            MEMBER_ENDS[index],
            1,
        ),
        row("class", "Members", 1, 450, 0),
    ]
}

fn members(ext: &str, shapes: &[usize]) {
    let file = path(ext, "members");
    let repo = Repo::build(&[&file]);
    with_endings(&repo, &file, || {
        for &shape in shapes {
            for layout in 0..4 {
                let index = shape * 4 + layout;
                let rows = member_rows(index);
                check(&repo, &file, MEMBER_STARTS[index] - 1, &rows[1..]);
                for line in MEMBER_STARTS[index]..=MEMBER_ENDS[index] {
                    let mut expected = rows.clone();
                    if shape == 5 && line == MEMBER_STARTS[index] + 9 {
                        expected.insert(
                            0,
                            row(
                                "method",
                                &format!("Members.object{layout}.leaf"),
                                line,
                                line,
                                2,
                            ),
                        );
                    }
                    check(&repo, &file, line, &expected);
                }
                check(&repo, &file, MEMBER_ENDS[index] + 1, &rows[1..]);
            }
        }
    });
    assert!(!repo.root.join(".scout").exists());
}

#[test]
fn decorator_spans_ac_1_typescript_classes() {
    crate::test_process::run_test(None, || {
        classes("ts");
    })
}
#[test]
fn decorator_spans_ac_2_typescript_methods() {
    crate::test_process::run_test(None, || {
        members("ts", &[0]);
    })
}
#[test]
fn decorator_spans_ac_3_typescript_properties() {
    crate::test_process::run_test(None, || {
        members("ts", &[1, 2, 3, 4, 5]);
    })
}
#[test]
fn decorator_spans_ac_4_typescript_accessors() {
    crate::test_process::run_test(None, || {
        members("ts", &[6, 7]);
    })
}
#[test]
fn decorator_spans_ac_5_tsx_classes() {
    crate::test_process::run_test(None, || {
        classes("tsx");
    })
}
#[test]
fn decorator_spans_ac_6_tsx_methods() {
    crate::test_process::run_test(None, || {
        members("tsx", &[0]);
    })
}
#[test]
fn decorator_spans_ac_7_tsx_properties() {
    crate::test_process::run_test(None, || {
        members("tsx", &[1, 2, 3, 4, 5]);
    })
}
#[test]
fn decorator_spans_ac_8_tsx_accessors() {
    crate::test_process::run_test(None, || {
        members("tsx", &[6, 7]);
    })
}
#[test]
fn decorator_spans_ac_9_javascript_classes() {
    crate::test_process::run_test(None, || {
        classes("js");
    })
}
#[test]
fn decorator_spans_ac_10_javascript_methods() {
    crate::test_process::run_test(None, || {
        members("js", &[0]);
    })
}
#[test]
fn decorator_spans_ac_11_javascript_properties() {
    crate::test_process::run_test(None, || {
        members("js", &[1, 2, 3, 4, 5]);
    })
}
#[test]
fn decorator_spans_ac_12_javascript_accessors() {
    crate::test_process::run_test(None, || {
        members("js", &[6, 7]);
    })
}

#[test]
fn decorator_spans_ac_13_attachment_boundaries() {
    crate::test_process::run_test(None, || {
        for ext in ["ts", "tsx", "js"] {
            let file = path(ext, "boundaries");
            let repo = Repo::build(&[&file]);
            with_endings(&repo, &file, || {
                let class = row("class", "Plain", 2, 35, 0);
                check(&repo, &file, 1, &[]);
                for line in [3, 5, 7, 9, 11, 12, 13, 18, 20, 21, 23, 24, 26, 27, 31] {
                    check(&repo, &file, line, std::slice::from_ref(&class));
                }
                for (start, end, kind, name) in [
                    (4, 4, "method", "method"),
                    (6, 6, "method", "access"),
                    (8, 8, "method", "access"),
                    (10, 10, "arrow", "arrow"),
                    (15, 17, "method", "decorated"),
                    (19, 19, "method", "following"),
                    (22, 22, "method", "afterSemicolon"),
                    (25, 25, "method", "afterStatic"),
                    (28, 28, "method", "afterField"),
                    (32, 34, "method", "last"),
                ] {
                    for line in start..=end {
                        check(
                            &repo,
                            &file,
                            line,
                            &[
                                row(kind, &format!("Plain.{name}"), start, end, 1),
                                class.clone(),
                            ],
                        );
                    }
                }
                check(
                    &repo,
                    &file,
                    14,
                    &[row("method", "Plain.object.leaf", 14, 14, 1), class.clone()],
                );
                check(
                    &repo,
                    &file,
                    29,
                    &[
                        row("property", "Plain.decoratedField", 29, 29, 1),
                        row("method", "Plain.plainAfterField", 29, 29, 1),
                        class.clone(),
                    ],
                );
                check(
                    &repo,
                    &file,
                    30,
                    &[
                        row("method", "Plain.decoratedMethod", 30, 30, 1),
                        row("method", "Plain.plainAfterMethod", 30, 30, 1),
                        class,
                    ],
                );
            });
        }
    })
}

#[test]
fn decorator_spans_ac_14_suffixes_and_crlf() {
    crate::test_process::run_test(None, || {
        for (source, suffixes) in [
            ("ts", &["ts", "mts", "cts"][..]),
            ("tsx", &["tsx"][..]),
            ("js", &["js", "jsx", "mjs", "cjs"][..]),
        ] {
            let file = path(source, "members");
            let class_file = path(source, "classes");
            let repo = Repo::build(&[&file, &class_file]);
            let content = fs::read_to_string(repo.root.join(&file)).unwrap();
            let class_content = fs::read_to_string(repo.root.join(&class_file)).unwrap();
            for suffix in suffixes {
                for (ending, bytes) in [
                    ("lf", content.clone()),
                    ("crlf", content.replace('\n', "\r\n")),
                ] {
                    let target = format!("{ending}.{suffix}");
                    fs::write(repo.root.join(&target), bytes).unwrap();
                    let class_target = format!("class-{ending}.{suffix}");
                    fs::write(
                        repo.root.join(&class_target),
                        if ending == "lf" {
                            class_content.clone()
                        } else {
                            class_content.replace('\n', "\r\n")
                        },
                    )
                    .unwrap();
                    check(
                        &repo,
                        &class_target,
                        2,
                        &[row("class", "Class0_0", 2, 11, 0)],
                    );
                    for index in [0, 4, 8, 12, 16, 20, 24, 28] {
                        check(&repo, &target, MEMBER_STARTS[index], &member_rows(index));
                    }
                }
            }
            assert!(!repo.root.join(".scout").exists());
        }
    })
}

#[test]
fn decorator_spans_ac_14_current_bytes_and_store_are_independent() {
    crate::test_process::run_test(None, || {
        let file = path("ts", "members");
        let repo = Repo::build(&[&file]);
        check(&repo, &file, 3, &member_rows(0));
        assert!(!repo.root.join(".scout").exists());
        repo.map();
        let before = snapshot_dir(&repo.root.join(".scout"));
        check(&repo, &file, 3, &member_rows(0));
        let content = fs::read_to_string(repo.root.join(&file)).unwrap();
        fs::write(repo.root.join(&file), format!("\n{content}")).unwrap();
        let mut moved = member_rows(0);
        for r in &mut moved {
            r.start += 1;
            r.end += 1;
        }
        check(&repo, &file, 4, &moved);
        assert_eq!(before, snapshot_dir(&repo.root.join(".scout")));
    })
}

#[test]
fn decorator_spans_ac_13_literal_names_and_trivia() {
    crate::test_process::run_test(None, || {
        for ext in ["ts", "tsx", "js"] {
            let repo = Repo::build(&[]);
            let file = format!("names.{ext}");
            fs::write(repo.root.join(&file), "// before\n@wrap(\"@text\")\n/* @decoy */\nclass Café {\n/** before */\n@wrap(\"\")\n// @decoy\nnaïve = { leaf() {} };\n// before\nplain() {}\n}\n").unwrap();
            check(&repo, &file, 1, &[]);
            let class = row("class", "Café", 2, 11, 0);
            for line in [2, 3, 4, 5, 9, 11] {
                check(&repo, &file, line, std::slice::from_ref(&class));
            }
            for line in [6, 7] {
                check(
                    &repo,
                    &file,
                    line,
                    &[row("property", "Café.naïve", 6, 8, 1), class.clone()],
                );
            }
            check(
                &repo,
                &file,
                8,
                &[
                    row("method", "Café.naïve.leaf", 8, 8, 2),
                    row("property", "Café.naïve", 6, 8, 1),
                    class.clone(),
                ],
            );
            check(
                &repo,
                &file,
                10,
                &[row("method", "Café.plain", 10, 10, 1), class],
            );
        }
    })
}
