//! Publish call shapes through extraction and resolution.

mod test_process;

use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
struct Hop {
    file: String,
    line: u64,
    message: String,
    handler: String,
    evidence: String,
}

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
    registry: test_process::TestPath,
}

impl Fixture {
    fn new() -> Self {
        let root = test_process::fresh_dir("devscout-bus-call-shapes");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/bus-call-shapes");
        for entry in fs::read_dir(source).unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().is_some_and(|ext| ext == "cs") {
                fs::copy(entry.path(), root.join(entry.file_name())).unwrap();
            }
        }
        let registry = root.join("registry.json");
        let fixture = Self {
            root,
            home,
            registry,
        };
        fixture.run(&["init", "--no-hooks"]);
        fixture.run(&["map", "."]);
        fixture
    }

    fn run(&self, args: &[&str]) {
        let output = test_process::devscout_command()
            .current_dir(&self.root)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", &self.registry)
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn hops(&self) -> Vec<Hop> {
        let graph: serde_json::Value =
            serde_json::from_slice(&fs::read(self.root.join(".scout/graph/graph.json")).unwrap())
                .unwrap();
        let mut hops: Vec<Hop> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| edge["kind"] == "bus-hop")
            .map(|edge| Hop {
                file: edge["from_file"].as_str().unwrap().to_string(),
                line: edge["from_line"].as_u64().unwrap(),
                message: edge["message"].as_str().unwrap().to_string(),
                handler: edge["to"].as_str().unwrap().to_string(),
                evidence: edge["evidence"].as_str().unwrap().to_string(),
            })
            .collect();
        hops.sort_by(|a, b| {
            (a.file.as_str(), a.line, a.message.as_str()).cmp(&(
                b.file.as_str(),
                b.line,
                b.message.as_str(),
            ))
        });
        hops
    }
}

fn from_file<'a>(hops: &'a [Hop], file: &str) -> Vec<&'a Hop> {
    hops.iter().filter(|hop| hop.file == file).collect()
}

fn message_name(hop: &Hop) -> &str {
    hop.message.rsplit('.').next().unwrap()
}

fn assert_site_pairs(sites: &[&Hop]) {
    let mut arrived = 0;
    let mut held = 0;
    for hop in sites {
        match message_name(hop) {
            "CrateArrived" => {
                assert!(hop.handler.ends_with(".ArrivedWorker"), "{hop:?}");
                arrived += 1;
            }
            "CrateHeld" => {
                assert!(hop.handler.ends_with(".HeldWorker"), "{hop:?}");
                held += 1;
            }
            other => panic!("unexpected message {other}: {hop:?}"),
        }
    }
    assert_eq!(
        (arrived, held),
        (3, 3),
        "each verb's three shapes: {sites:?}"
    );
}

fn control_evidence(hops: &[Hop], message: &str) -> String {
    let mut found = hops
        .iter()
        .filter(|hop| hop.file == "ControlSites.cs" && message_name(hop) == message);
    let first = found
        .next()
        .unwrap_or_else(|| panic!("no control hop for {message}: {hops:?}"))
        .evidence
        .clone();
    assert!(
        found.next().is_none(),
        "one control site per message: {message}"
    );
    first
}

fn assert_control_evidence(hops: &[Hop], sites: &[&Hop]) {
    let arrived = control_evidence(hops, "CrateArrived");
    let held = control_evidence(hops, "CrateHeld");
    for hop in sites {
        let expected = if message_name(hop) == "CrateArrived" {
            &arrived
        } else {
            &held
        };
        assert_eq!(&hop.evidence, expected, "{hop:?}");
    }
}

#[test]
fn bare_call_reaches_its_handler() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let sites = from_file(&hops, "BareCalls.cs");
        assert_eq!(sites.len(), 6, "{sites:?}");
        let mut lines: Vec<u64> = sites.iter().map(|hop| hop.line).collect();
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), 6, "one line per site: {sites:?}");
        assert_site_pairs(&sites);
        assert_control_evidence(&hops, &sites);
    })
}

#[test]
fn conditional_access_call_reaches_its_handler() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let sites = from_file(&hops, "ConditionalCalls.cs");
        assert_eq!(sites.len(), 6, "{sites:?}");
        let mut lines: Vec<u64> = sites.iter().map(|hop| hop.line).collect();
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), 6, "one line per site: {sites:?}");
        assert_site_pairs(&sites);
        assert_control_evidence(&hops, &sites);
    })
}

#[test]
fn bare_pass_through_promotes_its_wrapper() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let sites = from_file(&hops, "Wrapper.cs");
        assert_eq!(
            sites.len(),
            2,
            "a member-access call and a bare call of the wrapper both reach the handler: {sites:?}"
        );
        for hop in &sites {
            assert_eq!(message_name(hop), "CrateReturned", "{hop:?}");
            assert!(hop.handler.ends_with(".ReturnedWorker"), "{hop:?}");
        }
        assert_ne!(sites[0].line, sites[1].line, "{sites:?}");
    })
}

#[test]
fn guarded_bare_and_conditional_calls_emit_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let refused = from_file(&hops, "RefusedGuarded.cs");
        assert!(refused.is_empty(), "{refused:?}");
        assert!(
            !from_file(&hops, "ControlSites.cs").is_empty(),
            "the refused sites name messages a handler does receive, so no hop is not vacuous"
        );
    })
}

#[test]
fn rootless_bare_and_conditional_calls_emit_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let refused = from_file(&hops, "RefusedRootless.cs");
        assert!(refused.is_empty(), "{refused:?}");
        assert!(
            !from_file(&hops, "ControlSites.cs").is_empty(),
            "the refused sites name messages a handler does receive, so no hop is not vacuous"
        );
    })
}

#[test]
fn handle_and_bind_first_words_emit_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let refused = from_file(&hops, "RefusedHandleBind.cs");
        assert!(refused.is_empty(), "{refused:?}");
        assert!(
            !from_file(&hops, "ControlSites.cs").is_empty(),
            "the refused sites name messages a handler does receive, so no hop is not vacuous"
        );
    })
}

#[test]
fn bare_wrapper_around_a_rooted_house_verb_is_not_promoted() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let refused = from_file(&hops, "RefusedRelay.cs");
        assert!(refused.is_empty(), "{refused:?}");
        assert!(
            !from_file(&hops, "Wrapper.cs").is_empty(),
            "a seed-verb wrapper in the same fixture is promoted, so no hop is not vacuous"
        );
    })
}
