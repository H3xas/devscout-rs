use std::path::Path;

use crate::graph::{ExternalTypeUse, Graph, GRAPH_SCHEMA_VERSION};
use crate::query::Outcome;

use super::session;

pub(crate) struct ZeroHitAdvice {
    pub(crate) note: &'static str,
    pub(crate) hint: Option<String>,
}

impl From<&'static str> for ZeroHitAdvice {
    fn from(note: &'static str) -> Self {
        Self { note, hint: None }
    }
}

pub(crate) fn advice(
    root: &Path,
    graph: &Graph,
    query: &str,
    outcome: Outcome,
    note: &'static str,
) -> ZeroHitAdvice {
    let mut advice = ZeroHitAdvice::from(note);
    if outcome == Outcome::FallbackAdvised
        && session::validation_for(root)
            .is_some_and(|v| v.state == crate::freshness::FreshnessState::Fresh)
    {
        advice.hint = hint(graph, query);
    }
    advice
}

fn indexed_owner(graph: &Graph, spelling: &str) -> bool {
    graph.defs.iter().any(|d| {
        crate::repo_path::has_suffix(&d.file, ".cs")
            && d.kind != "enum-member"
            && if spelling.contains('.') {
                d.id.replace('+', ".") == spelling
            } else {
                d.name == spelling
            }
    })
}

fn identity(row: &ExternalTypeUse) -> &str {
    row.qualified.as_deref().unwrap_or(&row.name)
}

fn matching<'a>(graph: &'a Graph, spelling: &str) -> Result<Vec<&'a ExternalTypeUse>, ()> {
    if indexed_owner(graph, spelling) {
        return Err(());
    }
    let rows: Vec<_> = graph
        .external_type_uses
        .iter()
        .filter(|r| {
            if spelling.contains('.') {
                r.qualified.as_deref() == Some(spelling)
            } else {
                r.name == spelling
            }
        })
        .collect();
    if let Some(first) = rows.first() {
        if rows.iter().any(|r| identity(r) != identity(first)) {
            return Err(());
        }
    }
    Ok(rows)
}

pub(super) fn hint(graph: &Graph, query: &str) -> Option<String> {
    if graph.schema_version != GRAPH_SCHEMA_VERSION
        || !crate::graph::type_spelling(query)
        || !graph.external_type_uses.iter().all(ExternalTypeUse::valid)
    {
        return None;
    }
    let direct = matching(graph, query).ok()?;
    let owner = match query.rsplit_once('.') {
        Some((owner, _)) => Some((owner, matching(graph, owner).ok()?)),
        None => None,
    };
    let (spelling, rows) = match (direct.is_empty(), owner) {
        (false, None) => (query, direct),
        (false, Some((_, rows))) if rows.is_empty() => (query, direct),
        (true, Some((owner, rows))) if !rows.is_empty() => (owner, rows),
        _ => return None,
    };
    let site = rows
        .into_iter()
        .min_by(|a, b| crate::repo_path::cmp_keys(&a.file, &b.file).then(a.line.cmp(&b.line)))?;
    Some(format!(
        "type \"{spelling}\" is outside this index; source use: {}:{}",
        crate::repo_path::human_path(&site.file),
        site.line
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{extract, graph, resolve};

    fn graph(root: &Path, source: &str) -> Graph {
        resolve::resolve_graph(
            root,
            &[(
                "Use.cs".into(),
                graph::fragment_from_extraction(&extract::extract(source)),
            )],
        )
    }

    #[test]
    fn external_type_hint_ac2_whole_evidence_validation_prevents_ambiguity_laundering() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("outside-index-invalid");
            let mut g = graph(&root, "class Holder { Absent field; }");
            assert!(hint(&g, "Absent").is_some());
            for bad in [
                ExternalTypeUse {
                    name: "Absent".into(),
                    qualified: Some("Other.Absent".into()),
                    file: "../bad.cs".into(),
                    line: 1,
                },
                ExternalTypeUse {
                    name: "Absent".into(),
                    qualified: Some("Other.Absent".into()),
                    file: "Other.cs".into(),
                    line: 1,
                },
                ExternalTypeUse {
                    name: "Absent".into(),
                    qualified: Some("Other.Wrong".into()),
                    file: "Other.cs".into(),
                    line: 1,
                },
            ] {
                g.external_type_uses.push(bad);
                assert!(hint(&g, "Absent").is_none());
                g.external_type_uses.pop();
            }
            for query in [
                "",
                "Absent..Save",
                "-Absent",
                "Absent<T>",
                "Absent/Save",
                "Absent;class X{}",
                "Absent\n",
            ] {
                assert!(hint(&g, query).is_none(), "{query}");
            }
        })
    }

    #[test]
    fn external_type_hint_ac3_owned_advice_survives_graph_removal_without_reopening() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("outside-index-owned");
            let g = graph(&root, "class Holder { Absent field; }");
            let advice = ZeroHitAdvice {
                note: super::super::answer::ZERO_HIT_READ,
                hint: hint(&g, "Absent"),
            };
            assert!(advice.hint.is_some());
            drop(g);
            session::reset_loads();
            let mut stderr = String::new();
            super::super::answer::emit_zero_hit_note(
                &mut stderr,
                crate::exit::EXIT_NO_RESULT,
                Some(&advice),
                &root,
                Some("Absent"),
            );
            assert!(stderr.contains("outside this index"));
            assert_eq!(session::loads().graph_reads, 0);
        })
    }

    #[test]
    fn external_type_hint_ac1_unicode_identifiers_and_explicit_spelling() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("outside-index-unicode");
            let g = graph(&root, "class Holder { Réseau.Élément field; }");
            assert!(hint(&g, "Réseau.Élément").is_some());
            assert!(hint(&g, "Élément.Save").is_some());
            assert!(hint(&g, "Other.Élément").is_none());
        })
    }
    // The ordering comparison includes a non-UTF-8 Unix source name.
    #[cfg(unix)]
    #[test]
    fn external_type_hint_ac1_location_orders_native_paths_before_storage_encoding() {
        crate::test_process::run_test(None, || {
            let root = crate::test_process::fresh_dir("outside-index-native-order");
            let mut g = graph(&root, "class Holder { Absent field; }");
            let mut native = g.external_type_uses[0].clone();
            native.file = crate::repo_path::RepoPath::from_bytes(b"\xff.cs")
                .unwrap()
                .key();
            g.external_type_uses[0].file = "z.cs".into();
            g.external_type_uses.push(native);
            assert!(hint(&g, "Absent").unwrap().contains("source use: z.cs:1"));
            let fragment = crate::graph::fragment_from_extraction(&crate::extract::extract(
                "class Holder { Absent field; }",
            ));
            let collected = resolve::resolve_graph(
                &root,
                &[
                    (g.external_type_uses[1].file.clone(), fragment.clone()),
                    ("z.cs".into(), fragment),
                ],
            );
            assert_eq!(collected.external_type_uses[0].file, "z.cs");
        })
    }
}
