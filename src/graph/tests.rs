use super::*;
use std::path::PathBuf;

use super::paths::{
    atomic_write_bytes, atomic_write_json, fragments_cache_path, fragments_index_path, graph_dir,
    SUPERSEDED_CACHE_FILES,
};
use super::rebuild::graph_schema_is_current;

mod artifact;
mod cache;
mod compiler_facts;
mod containment;
mod def;
mod edge;
mod fragment_types;
mod imports;
mod lane;
mod ordered;
mod paths;
mod rebuild;

fn temp_dir(label: &str) -> PathBuf {
    crate::test_process::fresh_dir(&format!("scout-graph-test-{label}"))
}
