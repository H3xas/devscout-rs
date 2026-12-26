use std::cell::RefCell;
use std::collections::HashMap;

use super::super::scope::{glob_cost, reset_glob_cost, Bound, Ns, Tables, Target};

fn arc(t: &mut Tables, from: usize, to: usize) {
    let index = t.resolved.len();
    t.resolved.push(Bound {
        types: vec![Target::Module(to)],
        values: Vec::new(),
    });
    t.module_globs[from].push(index);
}

fn tables(topology: &str, size: usize, outcome: &str, name: &str, ns: Ns) -> Tables {
    tables_for_names(topology, size, outcome, &[name], ns)
}

fn tables_for_names(topology: &str, size: usize, outcome: &str, names: &[&str], ns: Ns) -> Tables {
    let mut t = Tables {
        defs: Vec::new(),
        def_by_path: HashMap::new(),
        items: vec![HashMap::new(); size + 2],
        leaves: Vec::new(),
        module_named: vec![HashMap::new(); size + 2],
        module_globs: vec![Vec::new(); size + 2],
        block_named: HashMap::new(),
        block_globs: HashMap::new(),
        block_parent: vec![vec![None]],
        resolved: Vec::new(),
        assoc: HashMap::new(),
        impl_self: HashMap::new(),
        impl_trait: HashMap::new(),
        opaque_modules: vec![false; size + 2],
        glob_cache: RefCell::new(HashMap::new()),
    };
    match topology {
        "chain" => {
            for from in 0..size {
                arc(&mut t, from, from + 1);
            }
        }
        "wide" => {
            for to in 1..=size {
                arc(&mut t, 0, to);
            }
        }
        "diamond" => {
            arc(&mut t, 0, 1);
            arc(&mut t, 0, 2);
            for from in 1..size {
                arc(&mut t, from, from + 1);
                if from + 2 <= size {
                    arc(&mut t, from, from + 2);
                }
            }
        }
        "cycle" => {
            arc(&mut t, 0, 1);
            for from in 1..size {
                arc(&mut t, from, from + 1);
            }
            arc(&mut t, size, 1);
        }
        _ => panic!("unknown topology: {topology}"),
    }
    for name in names {
        if outcome == "found" || outcome == "ambiguous" {
            let entry = t.items[size].entry((*name).to_string()).or_default();
            match ns {
                Ns::Type => entry.types.push(Target::Def(0)),
                Ns::Value => entry.values.push(Target::Def(0)),
            }
        }
    }
    if outcome == "ambiguous" {
        arc(&mut t, 0, size);
        for name in names {
            let entry = t.items[1].entry((*name).to_string()).or_default();
            match ns {
                Ns::Type => entry.types.push(Target::Def(1)),
                Ns::Value => entry.values.push(Target::Def(1)),
            }
        }
    }
    if outcome == "opaque" {
        t.opaque_modules[size] = true;
    }
    t.block_globs.insert((0, 0), t.module_globs[0].clone());
    t
}

fn lookup(t: &Tables, location: &str, name: &str, ns: Ns) -> (Vec<Target>, Vec<usize>) {
    let mut probe = Vec::new();
    let found = match location {
        "module" => t.in_module(0, name, ns, false, &mut probe),
        "block" => t.in_blocks(0, Some(0), name, ns, false, &mut probe),
        _ => panic!("unknown location: {location}"),
    };
    (found.unwrap_or_default(), probe)
}

fn change_first_glob(t: &mut Tables, size: usize) {
    t.resolved[0].types = vec![Target::Module(size + 1)];
    t.invalidate_glob_cache();
}

#[test]
fn cached_globs_replay_ordered_probes_and_invalidate_after_a_leaf_change() {
    crate::test_process::run_test(None, || {
        for location in ["module", "block"] {
            for ns in [Ns::Type, Ns::Value] {
                for outcome in ["found", "absent", "ambiguous", "opaque"] {
                    let mut t = tables("diamond", 32, outcome, "needle", ns);
                    reset_glob_cost();
                    let first = lookup(&t, location, "needle", ns);
                    let cold = glob_cost();
                    let second = lookup(&t, location, "needle", ns);
                    let warm = glob_cost();
                    assert_eq!(first, second, "{location} {outcome}");
                    assert_eq!(warm.visits, cold.visits, "warm lookup traversed again");
                    assert_eq!(warm.arcs, cold.arcs, "warm lookup examined arcs again");
                    change_first_glob(&mut t, 32);
                    let changed = lookup(&t, location, "needle", ns);
                    assert_ne!(first.1, changed.1, "changed glob must replay new probes");
                }
            }
        }
    })
}

#[test]
fn distinct_query_bindings_match_declared_outcomes_across_axes() {
    crate::test_process::run_test(None, || {
        for topology in ["chain", "wide", "diamond", "cycle"] {
            for location in ["module", "block"] {
                for ns in [Ns::Type, Ns::Value] {
                    for outcome in ["found", "absent", "ambiguous", "opaque"] {
                        let names = ["needle0", "needle1", "needle2"];
                        let t = tables_for_names(topology, 32, outcome, &names, ns);
                        for name in names {
                            let (found, _) = lookup(&t, location, name, ns);
                            let expected = match outcome {
                                "found" => 1,
                                "ambiguous" => 2,
                                _ => 0,
                            };
                            assert_eq!(
                                found.len(),
                                expected,
                                "{topology} {location} {outcome} {name}"
                            );
                        }
                    }
                }
            }
        }
    })
}

#[test]
fn cache_copy_work_counts_storage_replay_and_invalidation() {
    crate::test_process::run_test(None, || {
        let mut t = tables("chain", 32, "found", "needle", Ns::Type);
        reset_glob_cost();
        lookup(&t, "module", "needle", Ns::Type);
        let cold = glob_cost();
        assert_eq!(cold.copied_entries, 2 * (cold.probes + cold.candidates));
        lookup(&t, "module", "needle", Ns::Type);
        let warm = glob_cost();
        assert_eq!(
            warm.copied_entries - cold.copied_entries,
            warm.probes + warm.candidates - cold.probes - cold.candidates
        );
        change_first_glob(&mut t, 32);
        lookup(&t, "module", "needle", Ns::Type);
        let changed = glob_cost();
        assert_eq!(
            changed.copied_entries - warm.copied_entries,
            2 * (changed.probes + changed.candidates - warm.probes - warm.candidates)
        );
    })
}

#[test]
fn generated_glob_cost_row() {
    crate::test_process::run_test(None, || {
        let Ok(spec) = std::env::var("RESOLVER_COST_GLOB") else {
            return;
        };
        let parts: Vec<&str> = spec.split(',').collect();
        assert_eq!(parts.len(), 7);
        let topology = parts[0];
        let size: usize = parts[1].parse().unwrap();
        let queries: usize = parts[2].parse().unwrap();
        let outcome = parts[3];
        let ns = match parts[4] {
            "type" => Ns::Type,
            "value" => Ns::Value,
            other => panic!("unknown namespace: {other}"),
        };
        let location = parts[5];
        let shape = parts[6];
        let names: Vec<String> = (0..queries)
            .map(|i| {
                if shape != "distinct" {
                    "needle".to_string()
                } else {
                    format!("needle{i}")
                }
            })
            .collect();
        let distinct: Vec<&str> = if shape != "distinct" {
            vec!["needle"]
        } else {
            names.iter().map(String::as_str).collect()
        };
        let mut t = tables_for_names(topology, size, outcome, &distinct, ns);
        let mut ref_visits = 0;
        let mut ref_arcs = 0;
        for name in distinct {
            let reference = tables(topology, size, outcome, name, ns);
            reset_glob_cost();
            lookup(&reference, location, name, ns);
            let cost = glob_cost();
            ref_visits += cost.visits;
            ref_arcs += cost.arcs;
        }
        if shape == "mutate" {
            let mut reference = tables(topology, size, outcome, "needle", ns);
            change_first_glob(&mut reference, size);
            reset_glob_cost();
            lookup(&reference, location, "needle", ns);
            let cost = glob_cost();
            ref_visits += cost.visits;
            ref_arcs += cost.arcs;
        }
        reset_glob_cost();
        let mut result_bytes = 0;
        let mut probe_entries = 0;
        let mut first_found = None;
        let mut last_found = None;
        for (index, name) in names.iter().enumerate() {
            if shape == "mutate" && index == queries / 2 {
                change_first_glob(&mut t, size);
            }
            let (found, probe) = lookup(&t, location, name, ns);
            let mutated = shape == "mutate" && index >= queries / 2;
            assert_eq!(
                found.len(),
                match outcome {
                    "found" => usize::from(!mutated),
                    "ambiguous" =>
                        if mutated {
                            1
                        } else {
                            2
                        },
                    _ => 0,
                },
                "declared outcome mismatch: {topology} {location} {shape} {name}"
            );
            if index == 0 {
                first_found = Some(found.clone());
            }
            last_found = Some(found.clone());
            result_bytes += found.len() * std::mem::size_of::<Target>();
            probe_entries += probe.len();
        }
        if shape == "mutate" {
            assert_ne!(
                first_found, last_found,
                "changed import leaf must change lookup result"
            );
        }
        let cost = glob_cost();
        let (cache_entries, cache_payload_bytes) = t.glob_cache_stats();
        let row = serde_json::json!({
            "family": "glob", "topology": topology, "size": size, "queries": queries,
            "outcome": outcome, "namespace": parts[4], "location": location, "shape": shape,
            "vertices": size + 2, "arcs": t.resolved.len(), "distinct_keys": if shape == "distinct" {queries} else if shape == "mutate" {2} else {1},
            "vwork": cost.visits, "ework": cost.arcs, "vref": ref_visits, "eref": ref_arcs,
            "probes": probe_entries, "candidates": cost.candidates,
            "copied_entries": cost.copied_entries, "result_bytes": result_bytes,
            "cache_entries": cache_entries, "cache_payload_bytes": cache_payload_bytes,
        });
        println!("COST_ROW={row}");
    })
}
