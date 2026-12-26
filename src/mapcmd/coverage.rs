//! What a `map` run says about its own work: the summary line, and one line for
//! each thing the index leaves out.

use std::collections::HashSet;

use super::dispatch::{self, ParsedFile};
use super::{MapReport, PlanEntry};
use crate::freshness::relevance::is_within_scope;
use crate::index_coverage::IndexCoverage;
use crate::manifest::Value;
use crate::repo_path::human_path;

impl MapReport {
    /// The one-line `out` string `devscout map` reports. On a genuinely scoped
    /// run this describes the SCOPED work (`scoped_file_count`/`scope`), which is
    /// what this run actually decided; the out-of-scope merge is a silent,
    /// additional safety property the summary line does not mention.
    pub fn summary_line(&self) -> String {
        let graph_note = match (
            self.graph_rebuilt,
            self.graph_def_count,
            self.graph_edge_count,
        ) {
            (true, Some(defs), Some(edges)) => {
                format!(
                    "graph rebuilt in {:.2}s ({defs} defs, {edges} edges)",
                    self.graph_seconds
                )
            }
            _ => "graph unchanged".to_string(),
        };
        format!(
            "mapped {} files under {} (preserved {} agent purposes, downgraded {} changed, {} new, {} removed, {} ast signatures); {graph_note}",
            self.scoped_file_count,
            self.folders(),
            self.preserved,
            self.downgraded,
            self.added,
            self.removed,
            self.parsed_ast,
        )
    }

    fn folders(&self) -> String {
        let folders: Vec<String> = self.scope.iter().map(|dir| human_path(dir)).collect();
        folders.join(", ")
    }

    /// How many source files a narrower scope took out of the index.
    fn left_text(&self) -> Option<String> {
        let files = if self.left_index == 1 {
            "file"
        } else {
            "files"
        };
        (self.left_index > 0).then(|| {
            format!(
                "left the index: {} source {files} outside {}",
                self.left_index,
                self.folders()
            )
        })
    }

    /// The summary line, then one line for each gap. A run without a gap prints
    /// the summary line alone.
    pub fn text(&self) -> String {
        let mut lines = vec![self.summary_line()];
        lines.extend(self.left_text());
        lines.extend(self.coverage.unread_text());
        lines.extend(self.coverage.skipped_text());
        lines.join("\n")
    }
}

/// The manifest object with the optional `coverage` key as its last one.
pub(super) fn manifest(mut fields: Vec<(&str, Value)>, coverage: &IndexCoverage) -> Value {
    fields.extend(coverage.manifest_value().map(|value| ("coverage", value)));
    Value::object(fields)
}

/// The source files that the prior index held and that `scope` no longer
/// covers. Their manifest entries stay, so an entry that an earlier narrower run
/// already kept lies outside `scoped_dirs` and is not counted again.
pub(super) fn left_index(prior: Option<&Value>, scope: &[String]) -> usize {
    let Some(prior) = prior else { return 0 };
    let Some(Value::Array(dirs)) = prior.get("scoped_dirs") else {
        return 0;
    };
    let covered: Vec<String> = dirs
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    prior
        .get("entries")
        .and_then(Value::as_object)
        .unwrap_or_default()
        .iter()
        .filter(|(rel, _)| {
            dispatch::is_graph_source(rel)
                && is_within_scope(rel, &covered)
                && !is_within_scope(rel, scope)
        })
        .count()
}

/// The files of this run that are nested too deeply, in walk order. A reused
/// entry was not parsed again, so the prior manifest answers for it.
pub(super) fn skipped(plan: &[PlanEntry], prior: Option<&Value>) -> Vec<String> {
    let before: HashSet<String> = prior
        .map(|manifest| IndexCoverage::from_manifest(manifest).skipped)
        .unwrap_or_default()
        .into_iter()
        .collect();
    plan.iter()
        .filter(|entry| match &entry.parsed {
            Some(parsed) => matches!(parsed, ParsedFile::TooDeep(_)),
            None => entry.retain_prior && before.contains(&entry.rel),
        })
        .map(|entry| entry.rel.clone())
        .collect()
}
