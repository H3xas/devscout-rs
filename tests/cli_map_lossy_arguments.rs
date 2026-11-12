//! Call edges and raw source identity across lossy mapping and warm remapping.

mod test_process;

use std::fs;
use test_process::TestPath;

use serde_json::Value;
use sha2::{Digest, Sha256};

struct Fixture {
    _base: TestPath,
    repo: TestPath,
    home: TestPath,
}

impl Fixture {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let base = test_process::fresh_dir("devscout-map-lossy-arguments");
        let repo = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&home).unwrap();
        for (name, bytes) in files {
            fs::write(repo.join(name), bytes).unwrap();
        }
        let git = test_process::git_command()
            .args(["init", "-q", "."])
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(git.status.success(), "{git:?}");
        let fx = Self {
            _base: base,
            repo,
            home,
        };
        fx.run(&["init", "--no-hooks", "--no-map"]);
        fx
    }

    fn run(&self, args: &[&str]) -> Vec<u8> {
        let out = test_process::devscout_command()
            .args(args)
            .current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        out.stdout
    }

    fn rows(&self, symbol: &str, member: bool) -> Vec<(String, u64, String)> {
        let answer: Value = serde_json::from_slice(&self.run(&["refs", symbol, "--json"])).unwrap();
        let table = if member {
            &answer["members"][0]["inbound"]["uses-member"]
        } else {
            &answer["inbound"]["call"]
        };
        let mut rows: Vec<_> = table["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["file"].as_str().unwrap().to_owned(),
                    row["line"].as_u64().unwrap(),
                    row["source"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        rows.sort();
        rows
    }

    fn graph(&self) -> Vec<u8> {
        fs::read(self.repo.join(".git/scout/index/graph/graph.json")).unwrap()
    }

    fn assert_source_identity(&self, files: &[(&str, &[u8])]) {
        let digests = devscout_rs::freshness::record::read_digests(&self.repo).unwrap();
        let index: Value = serde_json::from_slice(
            &fs::read(self.repo.join(format!(
                ".git/scout/index/graph/fragments-index-v{}.json",
                devscout_rs::graph::fragment_generation()
            )))
            .unwrap(),
        )
        .unwrap();
        for (name, bytes) in files {
            assert_eq!(fs::read(self.repo.join(name)).unwrap(), *bytes);
            let hash = Sha256::digest(bytes);
            let hex = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
            assert_eq!(digests.files[*name], hex);
            let key = i64::from_be_bytes(hash[..8].try_into().unwrap());
            assert_eq!(index["entries"][*name].as_i64(), Some(key), "{index}");
        }
    }
}

const LEDGER: &[u8] = b"namespace App.Books { public static class Ledger { public static void Post(int amount) {} public static void Post(string text) {} } }\n";
const CONSUMER: &[u8] = b"using App.Books;\n\nnamespace App.Books\n{\n    public class Consumer\n    {\n        public void Run()\n        {\n            Ledger.Post(\xff\xfe1);\n            Ledger.Post(2);\n\n            Ledger.Post\xff(3);\n            Ledger.Post(\"caf\xc3\xa9 \xe6\x97\xa5\xe6\x9c\xac\xef\xbf\xbd\");\n        }\n    }\n}\n";
const CRLF: &[u8] = b"using App.Books;\r\nclass Other\r\n{\r\n    void Run()\r\n    {\r\n        Ledger.Post(\xfe7);\r\n        Ledger.Post(8);\r\n    }\r\n}\r\n";

#[test]
fn lossy_call_arguments_ac_1_csharp_initial_map_and_remap_keep_edges_and_lines() {
    crate::test_process::run_test(None, || {
        let files = [
            ("Ledger.cs", LEDGER),
            ("Consumer.cs", CONSUMER),
            ("Crlf.cs", CRLF),
        ];
        let fx = Fixture::new(&files);
        fx.run(&["map", "."]);
        let expected = vec![
            ("Consumer.cs".into(), 9, "Ledger.Post(��1);".into()),
            ("Consumer.cs".into(), 10, "Ledger.Post(2);".into()),
            ("Consumer.cs".into(), 12, "Ledger.Post�(3);".into()),
            (
                "Consumer.cs".into(),
                13,
                "Ledger.Post(\"café 日本�\");".into(),
            ),
            ("Crlf.cs".into(), 6, "Ledger.Post(�7);".into()),
            ("Crlf.cs".into(), 7, "Ledger.Post(8);".into()),
        ];
        assert_eq!(fx.rows("Post", true), expected);
        let graph = fx.graph();
        assert!(String::from_utf8(fx.run(&["map", "."]))
            .unwrap()
            .contains("graph unchanged"));
        assert_eq!(fx.rows("Post", true), expected);
        assert_eq!(fx.graph(), graph);
        fx.assert_source_identity(&files);
    })
}

#[test]
fn lossy_call_arguments_ac_5_raw_identity_and_unicode_survive_clean_and_lossy_maps() {
    crate::test_process::run_test(None, || {
        let corrupt = [
            ("Ledger.cs", LEDGER),
            ("Consumer.cs", CONSUMER),
            ("Crlf.cs", CRLF),
        ];
        let clean: Vec<_> = corrupt
            .iter()
            .map(|(name, bytes)| {
                (
                    *name,
                    bytes
                        .iter()
                        .copied()
                        .filter(|b| *b != 0xff && *b != 0xfe)
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let clean_files: Vec<_> = clean.iter().map(|(n, b)| (*n, b.as_slice())).collect();
        let damaged = Fixture::new(&corrupt);
        let control = Fixture::new(&clean_files);
        for fx in [&damaged, &control] {
            fx.run(&["map", "."]);
        }
        let normalize = |rows: Vec<(String, u64, String)>| {
            rows.into_iter()
                .map(|(file, line, _)| (file, line))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            normalize(damaged.rows("Post", true)),
            normalize(control.rows("Post", true))
        );
        for (fx, files) in [
            (&damaged, corrupt.as_slice()),
            (&control, clean_files.as_slice()),
        ] {
            let graph = fx.graph();
            assert!(String::from_utf8(fx.run(&["map", "."]))
                .unwrap()
                .contains("graph unchanged"));
            assert_eq!(fx.graph(), graph);
            fx.assert_source_identity(files);
        }
    })
}

fn imported_call_maps(ext: &str, import: &str) {
    let meter = format!("meter.{ext}");
    let consumer = format!("use-meter.{ext}");
    let source = [
        format!(
            "import {{ Meter }} from '{import}';\n\nexport function first() {{\n  return Meter("
        )
        .into_bytes(),
        b"\xff\xfe);\n}\n\nexport function second() {\n  return read(Meter());\n}\n".to_vec(),
    ]
    .concat();
    let files = [
        (
            meter.as_str(),
            b"export function Meter() { return 1; }\n".as_slice(),
        ),
        (consumer.as_str(), source.as_slice()),
    ];
    let fx = Fixture::new(&files);
    fx.run(&["map", "."]);
    let expected = vec![
        (consumer.clone(), 4, "return Meter(��);".into()),
        (consumer.clone(), 8, "return read(Meter());".into()),
    ];
    assert_eq!(fx.rows("Meter", false), expected);
    let graph = fx.graph();
    assert!(String::from_utf8(fx.run(&["map", "."]))
        .unwrap()
        .contains("graph unchanged"));
    assert_eq!(fx.rows("Meter", false), expected);
    assert_eq!(fx.graph(), graph);
    fx.assert_source_identity(&files);
}

#[test]
fn lossy_call_arguments_ac_4_javascript_imports_survive_map_and_remap() {
    crate::test_process::run_test(None, || {
        imported_call_maps("mjs", "./meter.mjs");
    })
}

#[test]
fn lossy_call_arguments_ac_4_typescript_imports_survive_map_and_remap() {
    crate::test_process::run_test(None, || {
        imported_call_maps("ts", "./meter");
    })
}
