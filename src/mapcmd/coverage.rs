//! What a `map` run says about its own work: the summary line, and one line for
//! each thing the index leaves out.

use super::MapReport;
use crate::index_coverage::IndexCoverage;
use crate::manifest::Value;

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
            self.scope.join(", "),
            self.preserved,
            self.downgraded,
            self.added,
            self.removed,
            self.parsed_ast,
        )
    }

    /// The summary line, then one line for each gap. A run without a gap prints
    /// the summary line alone.
    pub fn text(&self) -> String {
        let mut lines = vec![self.summary_line()];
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
