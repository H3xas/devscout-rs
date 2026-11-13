//! C# interface caller projection through the command boundary.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::Output;

struct Fixture {
    root: test_process::TestPath,
}

impl Fixture {
    fn new() -> Self {
        Self::with_calls(1)
    }

    fn with_calls(count: usize) -> Self {
        let root = test_process::fresh_dir("devscout-interface-callers");
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/interface-callers/Routes.cs"),
            root.join("Routes.cs"),
        )
        .unwrap();
        let path = root.join("Routes.cs");
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace("chime.Ring();", &"chime.Ring();\n".repeat(count));
        fs::write(&path, text).unwrap();
        let fixture = Self { root };
        assert!(fixture.run(&["init", "--no-hooks"]).status.success());
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .current_dir(&self.root)
            .env("SCOUT_REGISTRY", self.root.join("registry.json"))
            .env("SCOUT_CONTENT_DB", self.root.join("content.db"))
            .args(args)
            .output()
            .unwrap()
    }

    fn json(&self, verb: &str, seed: &str, flags: &[&str]) -> serde_json::Value {
        let mut args = vec![verb, seed, "--json"];
        args.extend_from_slice(flags);
        let out = self.run(&args);
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"))
    }
}

#[test]
fn interface_callers_ac_1_both_verbs_disclose_possible_interface_callers_in_every_mode() {
    test_process::run_test(None, || {
        let fx = Fixture::new();
        for verb in ["read", "refs"] {
            for mode in ["", "--compact", "--json"] {
                let mut args = vec![verb, "Bell.Ring"];
                if !mode.is_empty() {
                    args.push(mode);
                }
                let out = fx.run(&args);
                let text = String::from_utf8(out.stdout).unwrap();
                assert!(out.status.success(), "{verb} {mode}: {text}");
                assert!(text.contains("Lantern.IChime.Ring"), "{text}");
                assert!(text.contains("Lantern.IAlarm.Ring"), "{text}");
                assert!(text.contains("possible"), "{text}");
                if mode == "--json" {
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(v["outcome"], "hit");
                    let m = &v["members"][0];
                    assert_eq!(m["inbound"]["uses-member"]["total"], 0);
                    assert_eq!(m["interfaceCallers"].as_array().unwrap().len(), 2);
                    assert_eq!(
                        m["interfaceCallers"][0]["callers"]["rows"][0]["possible"],
                        true
                    );
                } else {
                    assert!(text.contains("0 direct inbound"), "{text}");
                }
            }
        }
    })
}

#[test]
fn interface_callers_ac_2_same_file_unrelated_member_has_no_counterpart() {
    test_process::run_test(None, || {
        let fx = Fixture::new();
        for verb in ["read", "refs"] {
            let v = fx.json(verb, "Unrelated.Ring", &[]);
            assert!(v["members"][0].get("interfaceCallers").is_none(), "{v}");
            let shared = fx.json(verb, "Gong.Ring", &[]);
            assert_eq!(
                shared["members"][0]["interfaceCallers"][0]["interfaceMember"],
                "Lantern.IChime.Ring"
            );
        }
    })
}

#[test]
fn interface_callers_ac_3_no_dispatch_restores_direct_zero_hit_in_every_mode() {
    test_process::run_test(None, || {
        let fx = Fixture::new();
        for verb in ["read", "refs"] {
            for mode in ["", "--compact", "--json"] {
                let mut args = vec![verb, "Bell.Ring", "--no-dispatch"];
                if !mode.is_empty() {
                    args.push(mode);
                }
                let out = fx.run(&args);
                assert_eq!(out.status.code(), Some(3));
                let text = String::from_utf8(out.stdout).unwrap();
                assert!(
                    !text.contains("interfaceCallers") && !text.contains("possible callers"),
                    "{text}"
                );
                if mode == "--json" {
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(v["outcome"], "zero-hit");
                }
            }
        }
    })
}

#[test]
fn interface_callers_ac_4_counterpart_without_callers_stays_zero_hit() {
    test_process::run_test(None, || {
        let fx = Fixture::new();
        for verb in ["read", "refs"] {
            let v = fx.json(verb, "Cushion.Rest", &[]);
            assert_eq!(v["outcome"], "zero-hit");
            let g = &v["members"][0]["interfaceCallers"][0];
            assert_eq!(g["interfaceMember"], "Lantern.IQuiet.Rest");
            assert_eq!(g["callers"]["total"], 0);
            assert_eq!(g["callers"]["rows"], serde_json::json!([]));
        }
    })
}

#[test]
fn interface_callers_ac_5_queries_preserve_graph_and_extension_order() {
    test_process::run_test(None, || {
        let fx = Fixture::new();
        let graph = fx.root.join(".scout/graph/graph.json");
        let before = graph_bytes(graph.parent().unwrap());
        for verb in ["read", "refs"] {
            let out = fx.run(&[verb, "Bell.Ring", "--json"]);
            let text = String::from_utf8(out.stdout).unwrap();
            let at = text.find("\"interfaceCallers\"").unwrap();
            assert!(at > text.find("\"manifestGap\"").unwrap());
            assert!(at < text.find("\"outcome\"").unwrap());
            assert_eq!(graph_bytes(graph.parent().unwrap()), before);
        }
    })
}

#[test]
fn interface_callers_ac_4_real_cap_all_and_picked_answers_agree_across_modes() {
    test_process::run_test(None, || {
        let fx = Fixture::with_calls(40);
        for verb in ["read", "refs"] {
            let v = fx.json(verb, "Bell.Ring", &[]);
            let groups = v["members"][0]["interfaceCallers"].as_array().unwrap();
            assert_eq!(groups[0]["callers"]["total"], 1);
            assert_eq!(groups[1]["callers"]["total"], 40);
            assert_eq!(groups[1]["callers"]["rows"].as_array().unwrap().len(), 29);
            assert_eq!(groups[1]["callers"]["dropped"], 11);
            for mode in ["", "--compact"] {
                let mut args = vec![verb, "Bell.Ring"];
                if !mode.is_empty() {
                    args.push(mode);
                }
                let out = fx.run(&args);
                assert!(out.status.success());
                assert!(String::from_utf8(out.stdout)
                    .unwrap()
                    .contains("possible callers summary: total=41 shown=30 dropped=11"));
            }
        }
        let v = fx.json("refs", "Bell.Ring", &["--all"]);
        assert_eq!(
            v["members"][0]["interfaceCallers"][1]["callers"]["rows"]
                .as_array()
                .unwrap()
                .len(),
            40
        );
        fs::write(
            fx.root.join("Other.cs"),
            "namespace Side; public class Bell { public void Ring() { } }",
        )
        .unwrap();
        assert!(fx.run(&["map"]).status.success());
        let refused = fx.json("refs", "Bell.Ring", &[]);
        let selected = refused["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .position(|c| c["owner"] == "Lantern.Bell")
            .unwrap()
            + 1;
        let number = selected.to_string();
        let picked = fx.json("refs", "Bell.Ring", &["--pick", &number, "--all"]);
        assert_eq!(
            picked["members"][0]["interfaceCallers"][1]["callers"]["rows"]
                .as_array()
                .unwrap()
                .len(),
            40
        );
        let all = fx.json("refs", "Bell.Ring", &["--pick", "all", "--all"]);
        assert!(all.to_string().contains("interfaceCallers"));
    })
}

fn graph_bytes(path: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut bytes = Vec::new();
    for entry in fs::read_dir(path).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            bytes.extend(graph_bytes(&entry.path()));
        } else {
            bytes.push((entry.path(), fs::read(entry.path()).unwrap()));
        }
    }
    bytes.sort_by(|a, b| a.0.cmp(&b.0));
    bytes
}
