//! Repository text in the output of the compiled binary: a name that holds a
//! line break or a control code stays on its row, `--json` holds the exact
//! name, and ordinary text keeps its bytes.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use fixture::stderr_of;
use fixture::{stdout_of, Fixture};

const SERVICE: &str =
    "namespace App;\r\npublic class Service\r\n{\r\n\tpublic void Run()\t{ }\r\n}\r\n";
const CALLER: &str = "namespace App;\r\npublic class Caller\r\n{\r\n\tpublic void Go(Service s) {\ts.Run();\t}\r\n}\r\n";

// The names that every text path of this file has to show on one line.
// Windows does not allow a control character in a file name.
#[cfg(unix)]
const NAMES: [(&str, &str); 4] = [
    ("a\nsecond line", "a\\nsecond line"),
    ("b\rsecond line", "b\\rsecond line"),
    ("c\u{1b}[2J", "c\\x1b[2J"),
    ("d\u{202e}", "d\\u{202e}"),
];

#[cfg(unix)]
fn assert_one_line_each(text: &str, what: &str) {
    assert!(
        !text.lines().any(|line| line.starts_with("second line")),
        "{what}: a name started a line: {text:?}"
    );
    assert!(
        !text
            .replace("\r\n", "\n")
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t') || ch == '\u{202e}'),
        "{what}: a control code got through: {text:?}"
    );
}

#[cfg(unix)]
#[test]
fn printable_output_ac_1_every_name_on_every_text_path() {
    crate::test_process::run_test(None, || {
        let mut files = vec![("src/Service.cs".to_string(), SERVICE.to_string())];
        for (at, (name, _)) in NAMES.iter().enumerate() {
            files.push((
                format!("src/{name}.cs"),
                CALLER.replace("Caller", &format!("Caller{at}")),
            ));
            // One name in several files, so that an offer needs the full id.
            let twin = format!("export class Twin {{\n  m{at}() {{}}\n}}\n");
            files.push((format!("src/{name}.ts"), twin.clone()));
            files.push((format!("src/copy{at}.ts"), twin));
        }
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_str()))
            .collect();
        let (fx, _) = Fixture::mapped("printable-list", &files);

        for verb in ["refs", "read", "impact"] {
            let text = stdout_of(&fx.run(&[verb, "Service"]));
            assert_one_line_each(&text, verb);
            for (_, shown) in NAMES {
                assert!(text.contains(&format!("src/{shown}.cs")), "{verb}: {text}");
            }
        }
        for (at, (name, shown)) in NAMES.iter().enumerate() {
            let find = stdout_of(&fx.run(&["find", &format!("Caller{at}")]));
            assert_one_line_each(&find, "find");
            assert!(find.contains(&format!("src/{shown}.cs")), "{find}");

            let body = fx.read(&format!("src/{name}.ts"));
            let offer = hook_read(&fx, &format!("src/{name}.ts"), &body, at);
            assert_eq!(offer, "", "no command holds such an id");
            let copy = hook_read(&fx, &format!("src/copy{at}.ts"), &body, at);
            assert_one_line_each(&copy, "hook");
            assert!(copy.contains(&format!("as src/{shown}.ts")), "{copy}");
        }
        let plain = hook_read(&fx, "src/Service.cs", SERVICE, 0);
        assert!(plain.contains("'devscout read Service'"), "{plain}");
    })
}

// The text that an agent reads from one read hook call, or nothing.
#[cfg(unix)]
fn hook_read(fx: &Fixture, rel: &str, body: &str, session: usize) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let lines = body.lines().count();
    let path = fx.root.join(rel).to_string_lossy().into_owned();
    let payload = serde_json::json!({
        "session_id": format!("s{session}"),
        "tool_name": "Read",
        "tool_input": { "file_path": path },
        "tool_response": { "type": "text", "file": {
            "filePath": path, "content": body, "numLines": lines, "startLine": 1, "totalLines": lines,
        } },
    });
    let mut child = fx
        .devscout_in(&fx.root)
        .args(["hook", "read"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(payload.to_string().as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let text = stdout_of(&out);
    if text.is_empty() {
        return text;
    }
    let answer: serde_json::Value = serde_json::from_str(&text).unwrap();
    let output = &answer["hookSpecificOutput"];
    let note = output["additionalContext"].as_str();
    let stub = output["updatedToolOutput"]["file"]["content"].as_str();
    note.or(stub).unwrap().to_string()
}

#[cfg(unix)]
#[test]
fn printable_output_ac_1_diagnostics_stay_on_one_line() {
    const CALLS: [&[&str]; 7] = [
        &["find", "Service"],
        &["refs", "Service"],
        &["read", "Service"],
        &["impact", "Service"],
        &["tests", "Service"],
        &["at", "src/None.cs:1"],
        &["batch"],
    ];
    fn assert_one_line(out: &std::process::Output, what: &str) {
        for text in [stdout_of(out), stderr_of(out)] {
            assert_one_line_each(&text, what);
        }
    }
    fn run(fx: &Fixture, dir: &Path, args: &[&str]) -> std::process::Output {
        fx.devscout_in(dir)
            .args(args)
            .env("SCOUT_EXPERIMENTAL", "at,batch")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    }
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("printable-folder");
        for (name, shown) in NAMES {
            let root = fx.base.join(name);
            for args in CALLS {
                let out = run(
                    &fx,
                    &fx.base,
                    &[&["-C", root.to_str().unwrap()], args].concat(),
                );
                assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
                assert_one_line(&out, &format!("{args:?} without a folder"));
                assert!(stdout_of(&out).contains(shown), "{args:?}: {out:?}");
            }
            std::fs::create_dir_all(root.join("src")).unwrap();
            std::fs::write(root.join("src/Service.cs"), SERVICE).unwrap();
            let init = run(&fx, &root, &["init", "--no-hooks"]);
            assert!(init.status.success(), "{init:?}");
            assert_one_line(&init, "init");
            for args in CALLS {
                assert_one_line(&run(&fx, &root, args), &format!("{args:?}"));
            }
            std::fs::write(root.join(".scout/manifest.json"), "{").unwrap();
            for args in CALLS {
                assert_one_line(&run(&fx, &root, args), &format!("{args:?} damaged"));
            }
            let find = stdout_of(&run(&fx, &root, &["find", "Service"]));
            assert!(find.contains(shown), "the path is named: {find}");
        }
    })
}

#[cfg(unix)]
#[test]
fn printable_output_ac_1_arguments_stay_on_one_line() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped("printable-arguments", &[("src/Service.cs", SERVICE)]);
        let edges = fx.base.join("edges.json");
        std::fs::write(&edges, "{}").unwrap();
        let parent = fx.base.join("parent");
        for (name, shown) in NAMES {
            std::fs::create_dir_all(parent.join(name).join(".git")).unwrap();
            let flag = format!("--{name}");
            let part = format!("part {name}");
            let calls: [(&Path, &[&str]); 19] = [
                (&fx.root, &["refs", "Service", &flag]),
                (&fx.root, &["read", "Service", &flag]),
                (&fx.root, &["impact", "Service", &flag]),
                (&fx.root, &["tests", "Service", &flag]),
                (&fx.root, &["find", "Service", &flag]),
                (&fx.root, &["map", &flag]),
                (&fx.root, &["stats", &flag]),
                (&fx.root, &["export", &part]),
                (&fx.root, &["at", &format!("src/{name}.cs:1")]),
                (&fx.root, &["audit", &flag]),
                (&fx.root, &["parse", &part]),
                (&fx.root, &["spans", &part]),
                (&fx.root, &["extract-dump", &part]),
                (&fx.root, &["clear", "--session", &part]),
                (&fx.root, &["import-edges", &part, "--repo", "r"]),
                (&fx.root, &["compiler-facts", "import", &part]),
                (&fx.root, &["init", "--no-hooks", "--no-map", &part]),
                (&parent, &["init", "--no-hooks", "--no-map"]),
                (&fx.root, &["map", &part]),
            ];
            for (dir, args) in calls {
                let out = fx
                    .devscout_in(dir)
                    .args(args)
                    .env("SCOUT_EXPERIMENTAL", "at,batch")
                    .output()
                    .unwrap();
                let text = stdout_of(&out) + &stderr_of(&out);
                assert_one_line_each(&text, &format!("{args:?}"));
                assert!(text.contains(shown), "{args:?}: {text}");
            }
        }
    })
}

// Windows does not allow a control character in a file name.
#[cfg(unix)]
#[test]
fn printable_output_ac_1_one_row_per_name() {
    use std::io::Write;
    use std::process::Stdio;

    crate::test_process::run_test(None, || {
        const NAME: &str = "src/a\nsecond line\u{1b}[2J.cs";
        const SHOWN: &str = "src/a\\nsecond line\\x1b[2J.cs";
        let (fx, _) = Fixture::mapped(
            "printable-names",
            &[("src/Service.cs", SERVICE), (NAME, CALLER)],
        );
        for args in [
            &["refs", "Service"][..],
            &["refs", "Service", "--compact"],
            &["refs", "Caller", "--out"],
            &["read", "Service"],
            &["impact", "Service"],
            &["find", "Caller"],
        ] {
            let text = stdout_of(&fx.run(args));
            assert!(text.contains(SHOWN), "{args:?}: {text:?}");
            assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
            assert!(
                !text.lines().any(|line| line.starts_with("second line")),
                "{args:?}: {text}"
            );
        }

        let json: serde_json::Value =
            serde_json::from_str(&stdout_of(&fx.run(&["refs", "Service", "--json"]))).unwrap();
        assert_eq!(
            json["inbound"]["uses-type"]["rows"][0]["file"], NAME,
            "JSON names the file exactly: {json}"
        );

        let mut child = fx
            .devscout_in(&fx.root)
            .arg("batch")
            .env("SCOUT_EXPERIMENTAL", "batch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"[\"refs\",\"Service\"]\n")
            .unwrap();
        let record: serde_json::Value =
            serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        assert_eq!(
            record["stdout"].as_str().unwrap(),
            stdout_of(&fx.run(&["refs", "Service"])),
            "a record holds the text of the single call"
        );
    })
}

#[test]
fn printable_output_ac_2_json_and_plain_text() {
    crate::test_process::run_test(None, || {
        let marked = CALLER.replace("s.Run();", "s.Run(); /* \u{202e} */");
        let (fx, _) = Fixture::mapped(
            "printable-json",
            &[("src/Service.cs", SERVICE), ("src/Caller.cs", &marked)],
        );
        let json = stdout_of(&fx.run(&["refs", "Service.Run", "--json"]));
        assert!(json.contains('\u{202e}'), "JSON keeps the source: {json}");
        assert!(!json.contains("\\\\u{202e}"), "{json}");
        let text = stdout_of(&fx.run(&["refs", "Service.Run"]));
        assert!(text.contains("s.Run(); /* \\u{202e} */"), "{text}");
        assert!(!text.contains('\u{202e}'), "{text}");
    })
}

#[test]
fn printable_output_ac_2_tabs_and_crlf() {
    crate::test_process::run_test(None, || {
        let (fx, _) = Fixture::mapped(
            "printable-tabs",
            &[("src/Service.cs", SERVICE), ("src/Caller.cs", CALLER)],
        );
        let body = "public class Service\r\n{\r\n\tpublic void Run()\t{ }\r\n}";
        let read = stdout_of(&fx.run(&["read", "Service"]));
        assert!(read.contains(body), "the body keeps its bytes: {read:?}");
        let find = stdout_of(&fx.run(&["find", "Run"]));
        assert!(
            find.contains("src/Service.cs:4  public void Run()\t{ }\n"),
            "a source row keeps its tab: {find:?}"
        );
    })
}

// The places of a JSON document that hold a string or a key of a map, each as
// the list of field names that leads to it.
fn places(value: &serde_json::Value, at: &str, found: &mut std::collections::BTreeSet<String>) {
    match value {
        serde_json::Value::String(_) => {
            found.insert(at.to_string());
        }
        serde_json::Value::Array(items) => {
            for item in items {
                places(item, &format!("{at}[]"), found);
            }
        }
        serde_json::Value::Object(fields) => {
            found.insert(format!("{at} keys"));
            for (key, item) in fields {
                places(item, &format!("{at}.{}", field_name(key)), found);
            }
        }
        _ => {}
    }
}

// A key that is repository text stands for every key of its map.
fn field_name(key: &str) -> &str {
    if key.contains(['.', '/']) {
        "*"
    } else {
        key
    }
}

fn break_at(value: &mut serde_json::Value, at: &str, place: &str, split: &impl Fn(&str) -> String) {
    match value {
        serde_json::Value::String(text) if at == place => *text = split(text),
        serde_json::Value::Array(items) => {
            for item in items {
                break_at(item, &format!("{at}[]"), place, split);
            }
        }
        serde_json::Value::Object(fields) => {
            for (key, item) in fields.iter_mut() {
                break_at(item, &format!("{at}.{}", field_name(key)), place, split);
            }
            if place == format!("{at} keys") {
                let broken = std::mem::take(fields).into_iter();
                *fields = broken.map(|(k, v)| (split(&k), v)).collect();
            }
        }
        _ => {}
    }
}

// Whatever a value of the index holds, it starts no line of text output.
#[test]
fn printable_output_ac_1_no_value_of_the_index_starts_a_line() {
    crate::test_process::run_test(None, || {
        let files = [
            ("src/Service.cs", "namespace App;\n/// <summary>Runs.</summary>\npublic class Service : IService\n{\n    public void Run() { }\n}\npublic interface IService { void Run(); }\npublic enum Color { Red }\npublic record Started;\npublic class Handler : IConsumer<Started> { }\n"),
            ("src/Caller.cs", "using System.Text;\nnamespace App;\npublic class Caller\n{\n    void Go(Service s, IService i, IBus bus) { s.Run(); i.Run(); bus.Publish(new Started()); var c = Color.Red; }\n    void Add(IServiceCollection s) { s.AddScoped<IService, Service>(); }\n}\n"),
            ("tests/ServiceTests.cs", "namespace App;\npublic class ServiceTests\n{\n    [Fact] public void Runs() { Service s = null; s.Run(); }\n}\n"),
            ("src/One.cs", "namespace A;\npublic class Twin { public void Shut() { } }\n"),
            ("src/Two.cs", "namespace B;\npublic class Twin { public void Shut() { } }\n"),
            ("src/shop.ts", "import { x } from './cart';\nexport function price() { return x(); }\n"),
            ("src/cart.ts", "import { price } from './shop';\nexport function x() { return price(); }\n"),
            ("src/lib.rs", "pub fn called() {}\npub fn caller() { called(); }\n"),
            ("src/Old.vb", "' Service\n"),
        ];
        let (fx, _) = Fixture::mapped("printable-index", &files);
        let calls: Vec<Vec<&str>> = [
            &["find", "Service"][..],
            &["find", "NoSuchName"],
            &["refs", "NoSuchName"],
            &["refs", "Servise"],
            &["refs", "Service"],
            &["refs", "Service.Run"],
            &["refs", "Caller", "--out"],
            &["refs", "Caller", "--out", "--compact"],
            &["refs", "IService.Run"],
            &["refs", "Color"],
            &["refs", "Handler"],
            &["refs", "Twin"],
            &["refs", "Shut"],
            &["refs", "Twin", "--pick", "all"],
            &["refs", "price", "--out"],
            &["refs", "called"],
            &["read", "Service"],
            &["read", "price", "--compact"],
            &["impact", "Service"],
            &["impact", "Handler"],
            &["impact", "src/shop.ts", "--compact"],
            &["tests", "Service"],
            &["tests", "Handler", "--compact"],
            &["tests", "Color"],
        ]
        .into_iter()
        .map(<[&str]>::to_vec)
        .collect();
        let lines: Vec<String> = calls
            .iter()
            .map(|call| serde_json::to_string(call).unwrap())
            .collect();

        let manifest = devscout_rs::freshness::validate::manifest_artifact_path(&fx.root).unwrap();
        let graph = devscout_rs::graph::graph_json_path(&fx.root).unwrap();
        let record = devscout_rs::freshness::record::record_path(&fx.root).unwrap();
        let mut tried = 0;
        let mut rows: Vec<String> = Vec::new();
        for artifact in [&manifest, &graph, &record] {
            let original = std::fs::read(artifact).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&original).unwrap();
            let mut all = std::collections::BTreeSet::new();
            places(&value, "", &mut all);
            for (place, ahead) in all
                .into_iter()
                .flat_map(|p| [(p.clone(), false), (p, true)])
            {
                let mut broken = value.clone();
                if ahead {
                    break_at(&mut broken, "", &place, &|text| format!("\n|{text}"));
                } else {
                    break_at(&mut broken, "", &place, &|text| format!("{text}\n|"));
                }
                std::fs::write(artifact, broken.to_string()).unwrap();
                for (call, record) in calls.iter().zip(batch(&fx, &lines.join("\n"))) {
                    for stream in ["stdout", "stderr"] {
                        let text = record[stream].as_str().unwrap();
                        if text.lines().any(|line| line.starts_with('|')) {
                            rows.push(format!("{place}, {call:?}: {text}"));
                        }
                    }
                }
                tried += 1;
            }
            std::fs::write(artifact, original).unwrap();
        }
        assert!(rows.is_empty(), "{}", rows.join("\n"));
        assert!(tried > 80, "{tried} places");
    })
}

#[test]
fn printable_output_ac_1_an_artifact_starts_no_line_of_its_status() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::mapped("printable-facts", &[("src/Service.cs", SERVICE)]).0;
        let facts = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/compiler-facts/candidate-with-occurrences.json");
        let mut facts: serde_json::Value =
            serde_json::from_slice(&std::fs::read(facts).unwrap()).unwrap();
        facts["occurrences"]["sites"][0]["resolution"] = "x\nsecond line".into();
        let artifact = devscout_rs::graph::compiler_facts_json_path(&fx.root).unwrap();
        std::fs::write(artifact, facts.to_string()).unwrap();
        let status = stdout_of(&fx.run(&["compiler-facts", "status"]));
        assert!(status.contains("1 x\\nsecond line"), "{status}");
        assert_eq!(status.lines().count(), 1, "{status}");
    })
}

fn batch(fx: &Fixture, lines: &str) -> Vec<serde_json::Value> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = fx
        .devscout_in(&fx.root)
        .arg("batch")
        .env("SCOUT_EXPERIMENTAL", "batch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(lines.as_bytes()).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    let records = stdout_of(&out);
    let records = records.lines().map(|l| serde_json::from_str(l).unwrap());
    records.collect()
}
