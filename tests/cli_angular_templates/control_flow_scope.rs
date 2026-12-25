use super::*;
use serde_json::json;

fn scoped_edges(graph: &Value) -> Vec<(String, u64, String, String)> {
    member_edges(graph)
        .into_iter()
        .filter(|(_, _, owner, _)| owner.contains("views.ts#"))
        .collect()
}

#[test]
fn angular_scope_ac_6_external_inline_shared_and_missing_members() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::of("angular-scope", "scope-views");
        let graph = fx.graph();
        for class in ["ScopedView", "SharedView"] {
            let target = owner("views.ts", class);
            for (member, lines) in [
                ("source", vec![2]),
                ("ready", vec![3]),
                ("items", vec![4]),
                ("caption", vec![5]),
                ("item", vec![6]),
                ("user", vec![7]),
                ("child", vec![9]),
            ] {
                assert_eq!(
                    edges_of(&graph, &target, member),
                    lines
                        .into_iter()
                        .map(|line| site("view.html", line))
                        .collect::<Vec<_>>(),
                    "{class}.{member}"
                );
            }
            for local in ["later", "i", "ref"] {
                assert!(edges_of(&graph, &target, local).is_empty());
            }
        }
        assert_eq!(
            edges_of(&graph, &owner("views.ts", "InlineView"), "caption"),
            [site("views.ts", 11)]
        );
        let rows = graph["template_unsupported"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r["reason"] == "unknown-member"));
        let refs = fx.refs_json("ScopedView.caption");
        assert!(!refs.to_string().is_empty());
        let before = scoped_edges(&graph);
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
        assert_eq!(scoped_edges(&fx.graph()), before);
        let html = fs::read_to_string(fx.repo.join("view.html")).unwrap();
        fs::write(
            fx.repo.join("view.html"),
            html.replace("{{caption}}", "{{caption}} {{source}}"),
        )
        .unwrap();
        fx.expect_ok(&["map", "."]);
        assert_eq!(
            edges_of(&fx.graph(), &owner("views.ts", "ScopedView"), "source"),
            [site("view.html", 2), site("view.html", 5)]
        );
    })
}

#[test]
fn angular_scope_ac_6_same_generation_prior_build_is_replaced() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::of("angular-scope", "scope-cache");
        let before = scoped_edges(&fx.graph());
        let directory = fx.repo.join(".scout/graph");
        let generation = devscout_rs::graph::fragment_generation();
        for name in [
            format!("fragments-v{generation}.json"),
            format!("fragments-index-v{generation}.json"),
        ] {
            let path = directory.join(name);
            let mut payload = read_json(&path);
            payload["build_identity"] = json!("0".repeat(64));
            if let Some(fragment) = payload["entries"]["view.html"].get_mut("fragment") {
                fragment["reads"] = json!([{"name":"i", "line":5}]);
            }
            if let Some(components) = payload["entries"]
                .get_mut("views.ts")
                .and_then(|entry| entry.get_mut("fragment"))
                .and_then(|fragment| fragment.get_mut("components"))
                .and_then(Value::as_array_mut)
            {
                for component in components {
                    if component["inline"].is_object() {
                        component["inline"] = json!({"reads":[{"name":"i", "line":11}]});
                    }
                }
            }
            write_json(&path, &payload);
        }
        assert!(fx.expect_ok(&["map", "."]).contains("graph rebuilt"));
        assert_eq!(scoped_edges(&fx.graph()), before);
        for name in [
            format!("fragments-v{generation}.json"),
            format!("fragments-index-v{generation}.json"),
        ] {
            let header = read_json(&directory.join(name));
            assert_ne!(header["build_identity"], "0".repeat(64));
        }
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
    })
}

#[test]
fn angular_scope_ac_6_unmodeled_inline_cooking_cannot_manufacture_members() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::of("angular-scope", "scope-inline-escapes");
        let cases = [
            r#"\u0040let x = source; {{x}}"#,
            r#"@let x = source; {{\u0078}}"#,
            r#"\x40let x = source; {{x}}"#,
            r#"@let x = source;\v{{x}}"#,
            "@le\\\nt x = source; {{x}}",
        ];
        for (index, source) in cases.iter().enumerate() {
            fs::write(fx.repo.join(format!("encoded-{index}.ts")), format!("import {{Component}} from '@angular/core';\n@Component({{template: '{source}'}})\nexport class Encoded{index} {{ source = null; x = null; u0078 = null; }}\n")).unwrap();
        }
        fs::write(fx.repo.join("cooked.ts"), "import {Component} from '@angular/core';\n@Component({template: '@let x = source;\\n{{x}}'})\nexport class Cooked { source = null; x = null; }\n").unwrap();
        fx.expect_ok(&["map", "."]);
        let graph = fx.graph();
        assert!(!member_edges(&graph)
            .iter()
            .any(|(file, _, _, _)| file.starts_with("encoded-")));
        let rows: Vec<_> = graph["template_unsupported"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["file"].as_str().unwrap().starts_with("encoded-"))
            .collect();
        assert_eq!(rows.len(), cases.len());
        assert!(rows
            .iter()
            .all(|row| row["reason"] == "unparsed-expression" && row["line"] == 2));
        assert_eq!(
            edges_of(&graph, &owner("cooked.ts", "Cooked"), "source"),
            [site("cooked.ts", 2)]
        );
        assert!(edges_of(&graph, &owner("cooked.ts", "Cooked"), "x").is_empty());
        assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
    })
}
