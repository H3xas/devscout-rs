use super::*;
use serde_json::json;

fn assert_boundaries(fx: &Fixture) {
    let graph = fx.graph();
    for (class, file, inline) in [
        ("External", "view.html", false),
        ("Inline", "components.ts", true),
    ] {
        for (member, lines) in [
            ("title", vec![1, 2, 3]),
            ("a", vec![3]),
            ("b", vec![3]),
            ("ready", vec![4]),
            ("later", vec![6]),
        ] {
            let expected: Vec<_> = if inline {
                vec![site(file, 3)]
            } else {
                lines.into_iter().map(|line| site(file, line)).collect()
            };
            assert_eq!(
                edges_of(&graph, &owner("components.ts", class), member),
                expected,
                "{class}.{member}"
            );
            assert_eq!(rows(&fx.refs_json(&format!("{class}.{member}"))), expected);
        }
        for local in ["local", "hidden"] {
            assert!(edges_of(&graph, &owner("components.ts", class), local).is_empty());
        }
        let gaps: Vec<_> = graph["template_unsupported"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["file"] == file)
            .collect();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert_eq!(gaps[0]["line"], if inline { 3 } else { 5 });
        assert_eq!(gaps[0]["reason"], "unparsed-expression");
    }
}

#[test]
fn angular_boundaries_ac_5_external_inline_refusals_cache_and_lines() {
    let fx = Fixture::of("angular-boundaries", "interpolation-boundaries");
    assert_boundaries(&fx);
    let directory = fx.repo.join(".scout/graph");
    let generation = devscout_rs::graph::fragment_generation();
    let cache = directory.join(format!("fragments-v{generation}.json"));
    let index = directory.join(format!("fragments-index-v{generation}.json"));
    let mut payload = read_json(&cache);
    let mut keys = read_json(&index);
    let identity = payload["build_identity"].clone();
    let entries = payload["entries"].clone();
    let mut removed = 0;
    let reads = payload["entries"]["view.html"]["fragment"]["reads"]
        .as_array_mut()
        .unwrap();
    reads.retain(|read| {
        let keep = read["name"] != "later";
        removed += usize::from(!keep);
        keep
    });
    for component in payload["entries"]["components.ts"]["fragment"]["components"]
        .as_array_mut()
        .unwrap()
    {
        if component["name"] == "Inline" {
            component["inline"]["reads"]
                .as_array_mut()
                .unwrap()
                .retain(|read| {
                    let keep = read["name"] != "later";
                    removed += usize::from(!keep);
                    keep
                });
        }
    }
    assert_eq!(removed, 2);
    payload["build_identity"] = json!("0".repeat(64));
    keys["build_identity"] = json!("0".repeat(64));
    assert_ne!(identity, payload["build_identity"]);
    write_json(&cache, &payload);
    write_json(&index, &keys);
    assert!(fx.expect_ok(&["map", "."]).contains("graph rebuilt"));
    assert_boundaries(&fx);
    assert_eq!(read_json(&cache)["entries"], entries);
    let pair: Vec<_> = [&cache, &index]
        .into_iter()
        .map(|p| {
            assert_eq!(read_json(p)["build_identity"], identity);
            (
                fs::read(p).unwrap(),
                fs::metadata(p).unwrap().modified().unwrap(),
            )
        })
        .collect();
    assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
    assert_boundaries(&fx);
    for (path, (bytes, time)) in [&cache, &index].into_iter().zip(pair) {
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), time);
    }
    for file in ["view.html", "components.ts"] {
        let path = fx.repo.join(file);
        let source = fs::read_to_string(&path).unwrap();
        fs::write(path, source.replace("{{ later }}", "{{ title }}")).unwrap();
    }
    assert!(fx.expect_ok(&["map", "."]).contains("graph rebuilt"));
    for class in ["External", "Inline"] {
        assert!(edges_of(&fx.graph(), &owner("components.ts", class), "later").is_empty());
    }
    assert!(fx.expect_ok(&["map", "."]).contains("graph unchanged"));
}
