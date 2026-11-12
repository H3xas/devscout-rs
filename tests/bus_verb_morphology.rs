//! Publish verb word matching through extraction and resolution.

mod test_process;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
    registry: test_process::TestPath,
}

impl Fixture {
    fn new() -> Self {
        let root = test_process::fresh_dir("devscout-bus-morphology");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/bus-verb-morphology");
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

    fn hops(&self) -> Vec<(String, String, String)> {
        let graph: serde_json::Value =
            serde_json::from_slice(&fs::read(self.root.join(".scout/graph/graph.json")).unwrap())
                .unwrap();
        graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|edge| edge["kind"] == "bus-hop")
            .map(|edge| {
                (
                    edge["from_file"].as_str().unwrap().to_string(),
                    edge["message"].as_str().unwrap().to_string(),
                    edge["to"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    fn publishes(&self, file: &str) -> Vec<(String, String, usize)> {
        let dir = self.root.join(".scout/graph");
        let mut caches: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("fragments-v") && name.ends_with(".json"))
            })
            .collect();
        caches.sort();
        assert_eq!(caches.len(), 1, "one fragment cache: {caches:?}");
        let cache: serde_json::Value =
            serde_json::from_slice(&fs::read(&caches[0]).unwrap()).unwrap();
        let fragment = &cache["entries"][file]["fragment"];
        assert!(fragment.is_object(), "{file}: no fragment entry");
        fragment["publishes"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        (
                            row["verb"].as_str().expect("publish verb").to_string(),
                            row["message"]
                                .as_str()
                                .expect("publish message")
                                .to_string(),
                            row["line"].as_u64().expect("publish line") as usize,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn from_file<'a>(
    hops: &'a [(String, String, String)],
    file: &str,
) -> Vec<&'a (String, String, String)> {
    hops.iter().filter(|hop| hop.0 == file).collect()
}

#[test]
fn rooted_house_verb_reaches_its_handler() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        for file in ["TryRoot.cs", "MoreRoot.cs"] {
            let matching = from_file(&hops, file);
            assert_eq!(matching.len(), 3, "{file}: {matching:?}");
            for (_, message, handler) in matching {
                assert!(message.ends_with(".ParcelNotice"), "{file}: {message}");
                assert!(handler.ends_with(".ParcelWorker"), "{file}: {handler}");
            }
        }
    })
}

#[test]
fn guarded_verb_emits_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let hops = fixture.hops();
        let matching = from_file(&hops, "Guarded.cs");
        assert_eq!(
            matching.len(),
            0,
            "Guarded.cs must not reach a registered handler: {matching:?}"
        );
    })
}

const GUARDED_GUARDS: [&str; 6] = ["Get", "Cancel", "Connect", "Can", "Is", "Has"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum MessageShape {
    Generic,
    Constructed,
}

impl MessageShape {
    fn call(self, verb: &str) -> String {
        match self {
            Self::Generic => format!("_bus.{verb}<QuietNotice>(default);"),
            Self::Constructed => format!("_bus.{verb}(new QuietNotice());"),
        }
    }
}

#[test]
fn guarded_verb_named_message_matrix_is_extracted() {
    crate::test_process::run_test(None, || {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/bus-verb-morphology/Guarded.cs");
        let source = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = source.lines().map(str::trim).collect();
        let extraction = devscout_rs::extract::extract(&source);

        let mut expected = Vec::new();
        for guard in GUARDED_GUARDS {
            for prefix in ["", "Try"] {
                let verb = format!("{prefix}{guard}Publish");
                for shape in [MessageShape::Generic, MessageShape::Constructed] {
                    expected.push((verb.clone(), shape));
                }
            }
        }

        let mut seen = HashSet::new();
        let mut publish_lines = HashSet::new();
        for publish in &extraction.publishes {
            let line = *lines
                .get(publish.line - 1)
                .unwrap_or_else(|| panic!("publish line {} is outside the fixture", publish.line));
            let (verb, shape) = expected
                .iter()
                .find(|(verb, shape)| *verb == publish.verb && shape.call(verb) == line)
                .unwrap_or_else(|| {
                    panic!(
                        "unexpected publish site: {publish:?} at line {}: {line}",
                        publish.line
                    )
                });
            assert_eq!(publish.message, "QuietNotice", "{publish:?}");
            assert_eq!(publish.arg_count, 1, "{publish:?}");
            assert!(publish.enclosing_method.is_none(), "{publish:?}");
            assert!(publish.enclosing_call.is_none(), "{publish:?}");
            assert!(
                seen.insert((verb.clone(), *shape)),
                "duplicate matrix cell: {publish:?} at line {}: {line}",
                publish.line
            );
            assert!(publish_lines.insert(line), "duplicate publish line: {line}");
        }

        assert_eq!(
            seen.len(),
            expected.len(),
            "missing matrix cells: {:?}",
            expected
                .iter()
                .filter(|cell| !seen.contains(*cell))
                .collect::<Vec<_>>()
        );
        assert_eq!(extraction.publishes.len(), expected.len());

        for guard in GUARDED_GUARDS {
            for prefix in ["", "Try"] {
                let verb = format!("{prefix}{guard}Publish");
                let identifier = format!("_bus.{verb}(notice);");
                assert!(
                    !publish_lines.contains(identifier.as_str()),
                    "the identifier site must stay outside the extracted set: {identifier}"
                );
            }
        }
    })
}

#[test]
fn root_inside_a_longer_word_emits_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        assert!(from_file(&fixture.hops(), "EmbeddedRoot.cs").is_empty());
    })
}

#[test]
fn rootless_generic_call_emits_no_hop() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        assert!(from_file(&fixture.hops(), "Rootless.cs").is_empty());
    })
}

#[test]
fn wrapper_around_a_rooted_house_verb_is_not_promoted() {
    crate::test_process::run_test(None, || {
        let fixture = Fixture::new();
        let publishes = fixture.publishes("Wrapper.cs");
        let forwards: Vec<_> = publishes
            .iter()
            .filter(|(verb, _, _)| verb == "Forward")
            .collect();
        assert_eq!(
            forwards,
            [&("Forward".to_string(), "QuietNotice".to_string(), 11)],
            "the wrapper call must be a recorded publish site: {publishes:?}"
        );
        let hops = fixture.hops();
        let wrapper = from_file(&hops, "Wrapper.cs");
        assert!(wrapper.is_empty(), "Wrapper.cs hops: {wrapper:?}");
    })
}
