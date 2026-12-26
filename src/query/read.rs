use std::path::Path;

use super::index::GraphIndex;
use super::member::MemberCandidate;
use super::refs::{build_refs_model_inner, line_has_token, RefsModel, RefsResult};
use super::refs_tables::{DEFAULT_CAP, INBOUND_CAP, OUTBOUND_CAP};
use super::source::LineCache;

// ============================================================================
// build_read_model -- the declaration span plus the same inbound answer.
// ============================================================================

/// The declaration span of a resolved def: the file, its 1-based start and
/// end lines, and the VERBATIM source text of those lines (no trim, no clip
///
/// -- a span is quoted, not summarized). `end_line` is what tree-sitter
/// delimited as the whole declaration node; when the file has changed since
/// the map, `end_line` is clamped to the file's current last line rather
/// than guessed upward, and a file that shrank below the span's start yields
/// no span at all.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadSpan {
    /// The file value.
    pub file: String,
    /// The start line value.
    pub start_line: usize,
    /// The end line value.
    pub end_line: usize,
    /// The source value. Empty for a stale span whose recorded first line no
    /// longer holds the declared name.
    pub source: String,
    /// Whether the file changed since the map, so the lines are the recorded
    /// ones.
    pub stale: bool,
}

/// The resolved `read` result for one symbol: everything `refs` answers,
///
/// plus the declaration span when one is on record. `span` is `None` for a
/// def with no recorded end (TS defs, a graph written before end lines were
/// extracted) and never faked from a start line alone.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadModel {
    /// The refs value.
    pub refs: RefsModel,
    /// The span value.
    pub span: Option<ReadSpan>,
}

/// The outcome of a `read` query -- the `refs` outcome set unchanged, so the
/// ambiguity and zero-hit discipline are literally the same code path's.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadResult {
    /// Represents `Resolved`.
    Resolved(Box<ReadModel>),
    /// A bare-member answer: one resolved-shaped model per declaring type.
    Members(Vec<RefsModel>),
    /// Represents `Ambiguous`.
    Ambiguous(Vec<String>),
    /// The `refs` outcome of the same name, unchanged (see
    /// `RefsResult::MemberAmbiguous`).
    MemberAmbiguous(Vec<MemberCandidate>),
    /// Represents `NotFound`.
    NotFound,
}

// Slices the mapped span out of the current file text. Fails closed: an
// unreadable file or a span past EOF degrades to "no span", which the
// renderer shows as a start-line-only answer, never as invented text. A file
// that changed since the map quotes its lines only while the first one still
// declares `name`; otherwise the span states the recorded lines alone.
fn read_span(
    root: &Path,
    model: &RefsModel,
    name: &str,
    end_line: usize,
    cache: &mut LineCache,
) -> Option<ReadSpan> {
    let site = model.sites.first()?;
    if end_line < site.line {
        return None;
    }
    let stale = cache.changed(root, &site.file);
    if stale && !line_has_token(cache.line(root, &site.file, site.line), name) {
        return Some(ReadSpan {
            file: site.file.clone(),
            start_line: site.line,
            end_line,
            source: String::new(),
            stale,
        });
    }
    let lines = cache.lines(root, &site.file)?;
    if site.line < 1 || site.line > lines.len() {
        return None;
    }
    // The map may be behind the working tree; quoting past EOF would invent
    // lines, so the end clamps to what the file actually has.
    let end = end_line.min(lines.len());
    let mut source = String::from(lines[site.line - 1].as_str());
    for line in &lines[site.line..end] {
        source.push('\n');
        source.push_str(line);
    }
    Some(ReadSpan {
        file: site.file.clone(),
        start_line: site.line,
        end_line: end,
        source,
        stale,
    })
}

/// `read` = `refs` resolution + capped-and-ranked inbound machinery, reused
///
/// wholesale (`out` stays off -- the verb answers "what declares this and
/// what points at it"), plus the one new fact: the declaration span.
pub fn build_read_model(index: &GraphIndex, query: &str) -> ReadResult {
    build_read_model_in(index, query, &mut LineCache::for_index(index))
}

/// [`build_read_model`] with the file cache of the answer that it belongs to.
pub(crate) fn build_read_model_in(
    index: &GraphIndex,
    query: &str,
    cache: &mut LineCache,
) -> ReadResult {
    let refs = build_refs_model_inner(
        index,
        query,
        false,
        DEFAULT_CAP,
        INBOUND_CAP,
        OUTBOUND_CAP,
        false,
        true,
        cache,
    );
    read_result_from_refs(index, refs, cache)
}

/// The `read` answer for an ALREADY RESOLVED `refs` result: every
/// non-resolved arm is `refs`' own outcome under a different name, and the
/// resolved arm adds the one fact `read` has that `refs` does not.
///
/// Split so a caller that resolved the refs side itself -- a `--pick`
/// candidate -- reaches the declaration span through the same mapping a
/// typed seed does, rather than a second copy of it.
pub(super) fn read_result_from_refs(
    index: &GraphIndex,
    refs: RefsResult,
    cache: &mut LineCache,
) -> ReadResult {
    match refs {
        RefsResult::Resolved(m) => {
            let span = index
                .def(&m.id)
                .filter(|d| d.end_line > 0)
                .and_then(|d| read_span(&index.root, &m, &d.name, d.end_line, cache));
            ReadResult::Resolved(Box::new(ReadModel { refs: m, span }))
        }
        RefsResult::Members(models) => ReadResult::Members(models),
        RefsResult::Ambiguous(ids) => ReadResult::Ambiguous(ids),
        RefsResult::MemberAmbiguous(candidates) => ReadResult::MemberAmbiguous(candidates),
        RefsResult::NotFound => ReadResult::NotFound,
    }
}
