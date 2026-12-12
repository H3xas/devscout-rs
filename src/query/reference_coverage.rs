use super::{GraphIndex, Outcome, RefsModel};

pub(crate) const PARTIAL: &str = "reference coverage: partial";
pub(crate) const EMPTY_NOTE: &str =
    "no indexed references; this does not mean the symbol is unused.";

pub(crate) fn applicable(index: &GraphIndex, query: &str, candidates: &[String]) -> bool {
    query
        .rsplit_once('#')
        .is_some_and(|(file, _)| crate::parse::ts_grammar_for(file).is_some())
        || candidates.iter().any(|id| {
            index
                .def(id)
                .is_some_and(|d| crate::parse::ts_grammar_for(&d.file).is_some())
        })
}

impl RefsModel {
    /// Whether the target belongs to the bounded JS/TS reference index.
    pub fn reference_coverage_partial(&self) -> bool {
        self.sites
            .iter()
            .any(|s| crate::parse::ts_grammar_for(&s.file).is_some())
    }

    /// The outcome of the requested reference tables, independently of row caps.
    pub fn reference_outcome(&self) -> Outcome {
        let inbound = super::inbound_reference_counts(&self.inbound).0;
        let outbound = self.outbound.as_ref().map_or(0, |o| {
            o.inherits.total
                + o.uses_type.total
                + o.uses_member.total
                + o.implements.total
                + o.overrides.total
                + o.imports.total
                + o.ts.named().iter().map(|(_, t)| t.total).sum::<usize>()
        });
        if self.reference_coverage_partial() && inbound + outbound + self.bus.total == 0 {
            Outcome::ZeroHit
        } else {
            Outcome::Hit
        }
    }
}

pub(crate) fn qualify(out: String, json: bool) -> String {
    if json {
        let at = out
            .rfind(",\"next\":")
            .or_else(|| out.rfind(",\"outcome\":"))
            .unwrap_or_else(|| out.len() - 1);
        let mut result = out;
        result.insert_str(at, ",\"referenceCoverage\":\"partial\"");
        result
    } else {
        format!("{out}\n{PARTIAL}")
    }
}

pub(crate) fn text(model: &RefsModel, out: &mut Vec<String>) {
    if model.reference_coverage_partial() {
        out.push(PARTIAL.into());
        if model.reference_outcome() == Outcome::ZeroHit {
            out.push(EMPTY_NOTE.into());
        }
    }
}
