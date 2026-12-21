use std::fs;
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::freshness::record::ArtifactIdentity;

use super::def::Def;
use super::edge::{Edge, EdgesByKind, HeuristicByTier, SemanticStats};
use super::lane::LaneStats;
use super::ordered::Percent1;
use super::paths::{atomic_write_json, graph_json_path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Represents `Stats`.
pub struct Stats {
    /// The def count value.
    pub def_count: usize,
    /// The file count value.
    pub file_count: usize,
    /// The edges by kind value.
    pub edges_by_kind: EdgesByKind,
    /// The ambiguous count value.
    pub ambiguous_count: usize,
    /// The ambiguous pct value.
    pub ambiguous_pct: Percent1,
    /// The unresolved external count value.
    pub unresolved_external_count: usize,
    /// Appended LAST, and always serialized (unlike the edge flag above): the
    /// key is written unconditionally, so a graph with no guesses still
    /// carries `"heuristic_edge_count":0`. `default` is for the READ side only
    /// -- a graph.json written before this counter existed has no such key,
    /// and it must read back as 0 rather than fail to parse.
    #[serde(default)]
    pub heuristic_edge_count: usize,
    /// Test-coverage stage -- appended LAST and always serialized, like the
    /// stage-4 counter above it. Counts merged DEF ROWS, not fragment entries,
    /// so a partial test class split across two files is one test def.
    #[serde(default)]
    pub test_def_count: usize,
    /// The TS resolver's own four counters, omitted entirely when the repo
    /// carries no TS fragment (the same omit-when-empty rule every other
    /// appended fact follows). Appended after `test_def_count`, and NOT last
    /// any more: `heuristic_by_tier` below is the newer fact and takes the
    /// tail, so a TS repo's stats block appends in the order the facts were
    /// added rather than interleaving the newest one before an older key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ts: Option<crate::tsgraph::TsStats>,
    /// The tier split of `heuristic_edge_count`, appended LAST and always
    /// serialized, like the two counters above it. `default` is for the READ
    /// side only: a graph.json written before the tiers existed has no such
    /// key and must read back as two zeros rather than fail to parse.
    ///
    /// A C#-only repo writes no `ts` key at all, so for such a tree this key
    /// still follows `test_def_count` directly and the bytes are unchanged.
    #[serde(default)]
    pub heuristic_by_tier: HeuristicByTier,
    /// Whether the repository's own handler registrations contributed to the
    /// message vocabulary the bus pass ran with. Appended LAST and written
    /// ONLY alongside a bus-hop count, so a graph with no hop carries no such
    /// key and its bytes are unchanged.
    ///
    /// `Some(false)` is the answer worth reading: the pass fell back to the
    /// handler shapes this engine ships because the repository registers its
    /// handlers somewhere this pass cannot see them -- by scanning an
    /// assembly, most often. Hops are still emitted, but their coverage is
    /// whatever the fallback shapes happened to match, which is a gap to
    /// state rather than one to infer from a low count.
    #[serde(
        default,
        rename = "bus_vocabulary_derived",
        skip_serializing_if = "Option::is_none"
    )]
    pub bus_vocabulary_derived: Option<bool>,
    /// The resolve-time compiler-fact consumption path's own run-level
    /// counters, appended LAST and omitted entirely when the semantic layer
    /// did not load for this run -- see `SemanticStats`'s own doc comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic: Option<SemanticStats>,
    /// Whether this run applied the enriched lane and, when it did not, why.
    /// Appended LAST, after `semantic`, and written only when a lane record
    /// is due -- an entry at the compiler-facts path or `--no-semantic` -- so
    /// a build with neither keeps its bytes unchanged. See `LaneStats`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<LaneStats>,
}

/// One row of the full name index. Field order (`name`, `kind`,
/// `file`, `line`, `owner`) is significant; `owner` carries the
/// declaring type's def id for a member and is omitted for a type, an enum
/// member, and every markup or resource key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphName {
    /// The name value.
    pub name: String,
    /// The kind value.
    pub kind: String,
    /// The file value.
    #[serde(deserialize_with = "crate::repo_path::deserialize_key")]
    pub file: String,
    /// The line value.
    pub line: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    /// The owner value.
    #[serde(deserialize_with = "crate::repo_path::deserialize_identifier")]
    pub owner: String,
}

/// One `.csproj` project as graph.json persists it.
///
/// Field order (`id`, `name`, `refs`, `test`) is significant, and the last two are
/// omit-when-empty/omit-when-false: a leaf project that references nothing
/// and is not a test project serializes as just its `id` and `name`.
///
/// Deliberately NOT `project::Unit`: that type also carries `dir`, which is
/// always `id`'s parent directory and so is recomputed on read rather than
/// stored (`project::units_from_graph`). Nothing about which FILE belongs to
/// which unit is persisted either -- `ProjectModel` derives that from the
/// unit list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphUnit {
    /// Repo-relative path to the `.csproj` file, which is also this unit's
    /// identity -- what `refs` entries name.
    pub id: String,
    /// The project name (the csproj file name without its extension).
    pub name: String,
    /// The `id`s of this project's DIRECT `ProjectReference` targets, not
    /// transitively closed. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// Whether this is a test project. Omitted when false.
    #[serde(default, skip_serializing_if = "is_not_test")]
    pub test: bool,
}

fn is_not_test(b: &bool) -> bool {
    !*b
}

/// The version stamped into every graph.json this build writes, and the one
/// `rebuild_graph` demands before it reuses an artifact it did not just
/// produce.
///
/// Bumped to 2 when `uses-member` edges gained `tier` and `member`, and to 3
/// when the `implements`/`overrides` edge kinds joined the graph: a
/// schema-2 graph is READABLE (the two new `edges_by_kind` counters default to
/// 0 and no edge of either new kind can be present) but it is missing facts
/// the query layer now reports, so it gets rebuilt rather than trusted.
/// Source identities use the canonical native-byte path representation. Older
/// graphs require a rebuild because their path spellings cannot prove identity.
pub const GRAPH_SCHEMA_VERSION: u32 = 6;

/// The first schema whose inbound edges carry the `inside` marker.
pub const INSIDE_MARKER_SCHEMA_VERSION: u32 = 4;

/// A source-written C# type use whose declaration the graph could not resolve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalTypeUse {
    /// The leaf spelling used by exact bare queries.
    pub name: String,
    /// Only source-written qualification can establish a dotted identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualified: Option<String>,
    /// Repository-relative source identity, never an absolute path.
    #[serde(deserialize_with = "crate::repo_path::deserialize_key")]
    pub file: String,
    /// One-based source-use line, rather than a declaration location.
    pub line: usize,
}

pub(crate) fn type_spelling(value: &str) -> bool {
    if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let source = format!("class __Advice {{ {value} __field; }}");
    let units = crate::parse::utf16_units(&source);
    let Some(tree) = crate::parse::parse_csharp(&units) else {
        return false;
    };
    let root = tree.root_node();
    if root.has_error() {
        return false;
    }
    let Some(class) = root.named_child(0) else {
        return false;
    };
    let Some(body) = class.child_by_field_name("body") else {
        return false;
    };
    let Some(field) = body.named_child(0) else {
        return false;
    };
    let Some(declaration) = field.named_child(0) else {
        return false;
    };
    let Some(ty) = declaration.child_by_field_name("type") else {
        return false;
    };
    fn named(node: tree_sitter::Node) -> bool {
        match node.kind() {
            "identifier" => true,
            "qualified_name" => crate::extract::text::semantic_named_children(node)
                .into_iter()
                .all(named),
            _ => false,
        }
    }
    named(ty) && crate::parse::node_text(ty, &crate::parse::utf16_bytes(&units)) == value
}

impl ExternalTypeUse {
    pub(crate) fn valid(&self) -> bool {
        type_spelling(&self.name)
            && !self.name.contains('.')
            && self.qualified.as_deref().is_none_or(|q| {
                type_spelling(q)
                    && q.rsplit_once('.')
                        .is_some_and(|(_, leaf)| leaf == self.name)
            })
            && crate::repo_path::RepoPath::from_key(&self.file).is_ok()
            && crate::repo_path::has_suffix(&self.file, ".cs")
            && self.line > 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Represents `Graph`.
pub struct Graph {
    /// The schema version value.
    pub schema_version: u32,
    /// The built at head value.
    pub built_at_head: Option<String>,
    /// The defs value.
    pub defs: Vec<Def>,
    /// The edges value.
    pub edges: Vec<Edge>,
    /// The stats value.
    pub stats: Stats,
    /// Appended LAST, after `stats`, and omitted when empty: the
    /// house rule for every added field, and what keeps a graph built over a
    /// set that declares no name byte-identical to what it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<GraphName>,
    /// The repo's `.csproj` projects, sorted by `id` -- appended after
    /// `names`, and omitted entirely when the repo declares none. A tree with
    /// no `.csproj` therefore serializes exactly as it did before the project
    /// model existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<GraphUnit>,
    /// Imports left unresolved by a declared TypeScript module mode.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_imports: Vec<crate::tsgraph::UnresolvedImport>,
    /// The transport configuration facts, appended LAST and omitted when
    /// empty, so a repository that states none keeps its bytes. See
    /// `transport::TransportFact`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transport: Vec<crate::transport::TransportFact>,
    /// The Angular template sites the index could not bind, appended LAST
    /// and omitted when empty, so a repository with no component keeps its
    /// bytes. See `tsgraph::TemplateUnsupported`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub template_unsupported: Vec<crate::tsgraph::TemplateUnsupported>,
    /// Explanatory sites share this snapshot's definitions, without adding edges.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "strict_external_type_uses"
    )]
    pub external_type_uses: Vec<ExternalTypeUse>,
}

fn strict_external_type_uses<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<ExternalTypeUse>, D::Error> {
    let rows = Vec::<ExternalTypeUse>::deserialize(d)?;
    if rows.iter().all(ExternalTypeUse::valid) {
        Ok(rows)
    } else {
        Err(serde::de::Error::custom(
            "invalid outside-index type evidence",
        ))
    }
}

#[derive(Deserialize)]
struct QueryGraph {
    #[serde(flatten)]
    core: Graph,
    #[serde(default, deserialize_with = "query_external_type_uses")]
    external_type_uses: Vec<ExternalTypeUse>,
}

fn query_external_type_uses<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<ExternalTypeUse>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Vec<ExternalTypeUse>>(value)
        .ok()
        .filter(|rows| rows.iter().all(ExternalTypeUse::valid))
        .unwrap_or_default())
}

#[cfg(test)]
thread_local! {
    static GRAPH_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_graph_decodes() -> usize {
    GRAPH_DECODES.with(|count| count.replace(0))
}

/// Reads and deserializes the repository graph, returning `None` on failure.
pub fn read_graph(root: &Path) -> Option<Graph> {
    decode_graph(&fs::read(graph_json_path(root).ok()?).ok()?)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct GraphEvidence {
    pub(crate) identity: Option<ArtifactIdentity>,
    pub(crate) admitted: bool,
    pub(crate) changed: bool,
}

pub(crate) fn read_graph_observed(root: &Path) -> (Option<Graph>, GraphEvidence) {
    let Some(mut file) = graph_json_path(root)
        .ok()
        .and_then(|path| fs::File::open(path).ok())
    else {
        return (None, GraphEvidence::default());
    };
    let identity = file_identity(&file);
    let mut bytes = Vec::new();
    let graph = file
        .read_to_end(&mut bytes)
        .ok()
        .and_then(|_| decode_graph(&bytes));
    let evidence = GraphEvidence {
        identity,
        admitted: graph.is_some(),
        changed: identity != file_identity(&file),
    };
    (graph, evidence)
}

fn file_identity(file: &fs::File) -> Option<ArtifactIdentity> {
    file.metadata()
        .ok()
        .map(|meta| ArtifactIdentity::from_metadata(&meta))
}

fn deserialize_graph<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> serde_json::Result<T> {
    #[cfg(test)]
    GRAPH_DECODES.with(|count| count.set(count.get() + 1));
    serde_json::from_slice(bytes)
}

fn decode_graph(bytes: &[u8]) -> Option<Graph> {
    let QueryGraph {
        mut core,
        external_type_uses,
    } = deserialize_graph(bytes).ok()?;
    match core.schema_version {
        GRAPH_SCHEMA_VERSION => core.external_type_uses = external_type_uses,
        5 => {}
        _ => return None,
    }
    Some(core)
}

pub(crate) fn read_graph_for_reuse(root: &Path) -> std::io::Result<Option<Graph>> {
    let Ok(bytes) = fs::read(graph_json_path(root)?) else {
        return Ok(None);
    };
    match deserialize_graph::<Graph>(&bytes) {
        Ok(graph) => Ok((graph.schema_version == GRAPH_SCHEMA_VERSION).then_some(graph)),
        Err(error)
            if error
                .to_string()
                .contains(crate::repo_path::INVALID_ENCODING) =>
        {
            #[derive(Deserialize)]
            struct Header {
                schema_version: u32,
            }
            if serde_json::from_slice::<Header>(&bytes)
                .is_ok_and(|header| header.schema_version == GRAPH_SCHEMA_VERSION)
            {
                Err(std::io::Error::other(crate::repo_path::INVALID_ENCODING))
            } else {
                Ok(None)
            }
        }
        Err(_) => Ok(None),
    }
}

pub(crate) fn write_graph(root: &Path, graph: &Graph) -> io::Result<()> {
    atomic_write_json(&graph_json_path(root)?, graph)
}
