#![allow(dead_code)]

#[path = "../../src/transport/usings.rs"]
pub(crate) mod usings;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use usings::{Inputs, Read, UsingsEvidence};

pub(crate) struct Fixture {
    root: PathBuf,
    pub files: BTreeMap<String, Read>,
}

impl Fixture {
    pub fn memory(files: &[(&str, &str)]) -> Self {
        Self {
            root: PathBuf::from("/fixture"),
            files: files
                .iter()
                .map(|(p, s)| ((*p).into(), Read::Bytes(s.as_bytes().into())))
                .collect(),
        }
    }
    pub fn checked_in(name: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/transport-usings")
            .join(name);
        let mut files = BTreeMap::new();
        fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<String, Read>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, files);
                } else {
                    files.insert(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .replace('\\', "/"),
                        Read::Bytes(std::fs::read(path).unwrap().into()),
                    );
                }
            }
        }
        walk(&root, &root, &mut files);
        Self { root, files }
    }
    pub fn evaluate(&mut self, project: &str) -> UsingsEvidence {
        usings::evaluate(project, self)
    }
}

impl Inputs for Fixture {
    fn root(&self) -> &Path {
        &self.root
    }
    fn read(&mut self, rel: &str) -> Read {
        self.files.get(rel).cloned().unwrap_or(Read::Missing)
    }
}

pub(crate) fn oracle() -> serde_json::Value {
    serde_json::from_str(include_str!("../../fixtures/transport-usings/oracle.json")).unwrap()
}

pub(crate) fn assert_case(case: &serde_json::Value) {
    let name = case["name"].as_str().unwrap();
    let evidence = Fixture::checked_in(name).evaluate("app/Fixture.csproj");
    if case["refused"] == true {
        assert_eq!(evidence, UsingsEvidence::NoEvidence, "{name}");
    } else {
        let UsingsEvidence::Known {
            implicit_usings,
            namespaces,
        } = evidence
        else {
            panic!("{name}: refused");
        };
        assert_eq!(
            implicit_usings.unwrap_or_default(),
            case["implicit"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(serde_json::json!(namespaces), case["namespaces"], "{name}");
    }
}
