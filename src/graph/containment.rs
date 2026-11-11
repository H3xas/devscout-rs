// Marks each inbound edge whose reference lies inside its target's own
// declaration, so `read` can hide it without parsing at query time. The rule
// reads the graph value alone: the build-only reference points on each edge
// and the build-only extent on each def row. Edges or rows without them fall
// back to the line rule that `read` applied before the marker existed.

use std::collections::HashMap;

use super::{Def, Graph, Inside, InsideLevel};
use crate::extract::{Extent, Point};

/// Sets the `inside` level of every edge of the nine inbound kinds and drops
/// the build-only points and extents, so the graph then equals its read-back.
pub fn mark_inside(graph: &mut Graph) {
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, d) in graph.defs.iter().enumerate() {
        by_id.insert(d.id.as_str(), i);
    }
    let defs = &graph.defs;
    for edge in &mut graph.edges {
        let Some((file, line, targets)) = edge.inbound_site() else {
            continue;
        };
        let points = edge.inside().map_or(&[][..], Inside::points);
        let level = if targets.is_empty() {
            None
        } else {
            outermost(targets.iter().map(|to| {
                let target = &defs[*by_id.get(to)?];
                (target.file == file).then(|| level_of(defs, &by_id, target, line, points))?
            }))
        };
        if let Some(inside) = edge.inside_mut() {
            inside.settle(level);
        }
    }
    for d in &mut graph.defs {
        d.extent.0 = None;
    }
}

// The enum row an `enum-member` target belongs to: its id without the last
// `.` segment, of kind `enum`.
fn enum_of<'a>(defs: &'a [Def], by_id: &HashMap<&str, usize>, member: &Def) -> Option<&'a Def> {
    if member.kind != "enum-member" {
        return None;
    }
    let (enum_id, _) = member.id.rsplit_once('.')?;
    let row = &defs[*by_id.get(enum_id)?];
    (row.kind == "enum" && row.file == member.file).then_some(row)
}

fn level_of(
    defs: &[Def],
    by_id: &HashMap<&str, usize>,
    target: &Def,
    line: usize,
    points: &[Point],
) -> Option<InsideLevel> {
    let enum_row = enum_of(defs, by_id, target);
    match target.extent.0 {
        Some(extent) if !points.is_empty() => {
            let enum_extent = enum_row.and_then(|row| row.extent.0);
            outermost(points.iter().map(|&p| point_level(extent, enum_extent, p)))
        }
        _ => line_level(target, enum_row, line),
    }
}

fn point_level(target: Extent, enum_extent: Option<Extent>, p: Point) -> Option<InsideLevel> {
    if target.contains(p) {
        Some(InsideLevel::Target)
    } else if enum_extent.is_some_and(|e| e.contains(p)) {
        Some(InsideLevel::Enum)
    } else {
        None
    }
}

// An edge that merged several references, or that binds several definitions,
// takes the level farthest out: if one of them is outside, `read` lists the
// row.
fn outermost(mut levels: impl Iterator<Item = Option<InsideLevel>>) -> Option<InsideLevel> {
    levels.try_fold(InsideLevel::Target, |acc, level| level.map(|l| acc.max(l)))
}

fn line_level(target: &Def, enum_row: Option<&Def>, line: usize) -> Option<InsideLevel> {
    let in_span = |d: &Def| d.end_line >= d.line && (d.line..=d.end_line).contains(&line);
    if in_span(target) {
        Some(InsideLevel::Target)
    } else if enum_row.is_some_and(in_span) {
        Some(InsideLevel::Enum)
    } else {
        None
    }
}
