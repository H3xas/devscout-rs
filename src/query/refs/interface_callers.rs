use super::*;

/// One recorded interface counterpart and its possible caller occurrences.
#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceCallerGroup {
    /// Canonical interface owner and member identity.
    pub interface_member: String,
    /// Recorded member declaration sites.
    pub sites: Vec<DefSite>,
    /// References to the interface member, without a runtime dispatch claim.
    pub callers: Table<InboundRow>,
}

pub(super) fn build(
    index: &GraphIndex,
    owner: &str,
    name: &str,
    cap: usize,
    cache: &mut LineCache,
) -> Vec<InterfaceCallerGroup> {
    let mut budget = cap;
    dispatch::implemented_member_sites(index, owner, name)
        .into_iter()
        .map(|(interface_member, sites)| {
            let interface_owner = interface_member.rsplit_once('.').unwrap().0;
            let edges = &index.graph.edges;
            let kept = verified_member_edges(index, edges, interface_owner, name, cache);
            let total = kept.len();
            let take = budget.min(total);
            budget -= take;
            let mut rows = kept[..take]
                .iter()
                .map(|&(e, heuristic)| {
                    let (file, line) = edge_loc(&edges[e]);
                    let (source, stale) = hit_source(&index.root, file, line, cache);
                    InboundRow {
                        file: file.to_string(),
                        line,
                        heuristic,
                        tier: row_tier(
                            heuristic,
                            edges[e].tier() == Some(graph::HeuristicTier::Ext),
                        ),
                        source,
                        occurrence_index: None,
                        stale,
                    }
                })
                .collect::<Vec<_>>();
            tag_inbound_rows(&mut rows);
            InterfaceCallerGroup {
                interface_member,
                sites: cache.marked(&index.root, sites),
                callers: Table {
                    total,
                    dropped: total - take,
                    rows,
                },
            }
        })
        .collect()
}
