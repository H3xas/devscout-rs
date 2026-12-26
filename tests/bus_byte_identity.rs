//! Byte identity for `map` on a repository with no message-bus site at all.
//! A later lane adds an optional per-edge hop-count field that must stay
//! ABSENT (not present-and-zero) when no bus hop exists, and must serialize
//! after every existing key so nothing already emitted shifts position. The
//! two fixtures here contain no bus call anywhere, so today's `map` output
//! is the baseline that field is required to leave untouched: pinning it
//! byte-for-byte means an added-but-empty key, or a key inserted anywhere
//! but last, changes the hash and fails loudly.
//!
//! Harness follows `tests/import_edges_byte_identity.rs`: a per-process temp
//! root, `SCOUT_REGISTRY` isolation, `init --no-hooks`, `map`, then a read
//! of `.scout/graph/graph.json`. These two fixtures are nested trees rather
//! than the flat file list that harness copies, so the copy step walks the
//! tree instead, the same way `tests/semantic_audit.rs` and
//! `tests/semantic_audit_direction.rs` already stage these exact fixtures.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::Output;

use sha2::{Digest, Sha256};

struct Fixture {
    root: test_process::TestPath,
    registry: test_process::TestPath,
}

impl Fixture {
    fn new(fixture_name: &str, trees: &[&str]) -> Self {
        let root = test_process::fresh_dir(&format!("devscout-bus-byte-identity-{fixture_name}"));
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture_name);
        for tree in trees {
            copy_tree_skip_build_output(&base.join(tree), &root.join(tree));
        }
        let registry = test_process::fresh_dir(&format!(
            "devscout-bus-byte-identity-registry-{fixture_name}.json"
        ))
        .join("registry.json");
        let fixture = Self { root, registry };
        let init = fixture.run(&["init", "--no-hooks"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let mut map_args = vec!["map"];
        map_args.extend_from_slice(trees);
        let map = fixture.run(&map_args);
        assert!(map.status.success(), "map failed: {map:?}");
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .current_dir(&self.root)
            .env("HOME", &self.root)
            .env("SCOUT_REGISTRY", &self.registry)
            .env("SCOUT_CONTENT_DB", self.root.join("content.db"))
            .args(args)
            .output()
            .unwrap()
    }

    fn graph_json_bytes(&self) -> Vec<u8> {
        fs::read(self.root.join(".scout/graph/graph.json")).unwrap()
    }
}

/// Recursive copy skipping any directory named `bin` or `obj`, the same
/// exclusion `tests/semantic_audit.rs` and `tests/semantic_audit_direction.rs`
/// already apply when staging these fixtures for indexing.
fn copy_tree_skip_build_output(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let file_type = entry.file_type().unwrap();
        if file_type.is_dir() {
            if name == "bin" || name == "obj" {
                continue;
            }
            copy_tree_skip_build_output(&entry.path(), &dst.join(&name));
        } else if file_type.is_file() {
            fs::copy(entry.path(), dst.join(&name)).unwrap();
        }
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

const SCHEMA_PREFIX: &str = r#"{"schema_version":6,"#;
const REFERENCE_SCHEMA_PREFIX: &str = r#"{"schema_version":5,"#;

// The reference pins core bytes; explanatory sites must occupy only the new tail.
fn core_bytes(bytes: Vec<u8>) -> Vec<u8> {
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with(SCHEMA_PREFIX));
    let marker = ",\"external_type_uses\":";
    let core = match text.find(marker) {
        Some(start) => {
            let tail = text[start + marker.len()..].strip_suffix('}').unwrap();
            serde_json::from_str::<Vec<devscout_rs::graph::ExternalTypeUse>>(tail).unwrap();
            format!("{}}}", &text[..start])
        }
        None => text,
    };
    core.replacen(SCHEMA_PREFIX, REFERENCE_SCHEMA_PREFIX, 1)
        .into_bytes()
}

// Reference bytes re-derived from the release/0.7.0 base binary (commit
// 771d5b6d49e07968362a447416cc2338ef5fc9e2), the last point before any
// bus-feature edit landed. `map` over a bus-free repository must keep
// producing them unchanged until a bus hop actually appears in the source.
// Re-derived when graph.json moved to schema 4: the seven edges whose
// reference lies inside its target's own declaration gained `"inside":"target"`.
// With those keys removed and the version set back to 3, the bytes equal the
// previous reference bytes.
// Re-derived when a bare read of a field or property gained an edge: 19 edges
// were added and the `uses-member` count follows. Every other byte is unchanged.
const SEMANTIC_LEN: usize = 43516;
const SEMANTIC_SHA256: &str = "8541522699d0ffe7dc866f93b8ad091505f7cbd9a1179c86f2c98eb1902d93e6";

// Re-derived when an explicit interface implementation stopped counting as a
// member of its declaring type: the one `this.Stamp()` edge in
// `MixedExplicit.cs` moved from that class to the base declaring the public
// `Stamp`, and every other byte is unchanged.
// Re-derived when `overload.Same(1)` selected OverloadBase.Same(int) instead
// of OverloadDerived.Same(string). The 107-edge count and every other graph
// field stayed identical to the previous fixture graph.
// Re-derived when a private field stopped hiding an accessible base member:
// `shadow.InheritedProp` selects Root instead of ShadowField. Every other
// graph byte stays unchanged.
// Re-derived for schema 4 by the same rule: four edges gained the key.
// Re-derived when a call and a bare read without a receiver gained an edge:
// four calls and six reads were added and the `uses-member` count follows.
// Every other byte is unchanged.
const DIRECTION_LEN: usize = 31596;
const DIRECTION_SHA256: &str = "1dcb394a2637b32056ed24d62623891167ae9aad198e02baf4c9f25a21ce4c62";

#[test]
fn graph_json_stays_byte_identical_on_csharp_semantic_which_has_no_bus_site() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new("csharp-semantic", &["src", "tests"]);
        let bytes = core_bytes(fx.graph_json_bytes());
        assert_eq!(
            bytes.len(),
            SEMANTIC_LEN,
            "graph.json length moved on a repository with no bus hop"
        );
        assert_eq!(
            hex_sha256(&bytes),
            SEMANTIC_SHA256,
            "graph.json bytes moved on a repository with no bus hop"
        );
        assert!(
            bytes.starts_with(REFERENCE_SCHEMA_PREFIX.as_bytes()),
            "normalized core retains the reference schema"
        );
    })
}

#[test]
fn graph_json_stays_byte_identical_on_csharp_direction_which_has_no_bus_site() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::new("csharp-direction", &["src"]);
        let bytes = core_bytes(fx.graph_json_bytes());
        assert_eq!(
            bytes.len(),
            DIRECTION_LEN,
            "graph.json length moved on a repository with no bus hop"
        );
        assert_eq!(
            hex_sha256(&bytes),
            DIRECTION_SHA256,
            "graph.json bytes moved on a repository with no bus hop"
        );
        assert!(
            bytes.starts_with(REFERENCE_SCHEMA_PREFIX.as_bytes()),
            "normalized core retains the reference schema"
        );
    })
}
