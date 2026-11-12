use super::{tier_rows, TierRow};
use std::collections::{BTreeMap, BTreeSet};
#[path = "release_cases.rs"]
mod release_cases;
#[path = "release_shell.rs"]
mod release_shell;
#[path = "release_templates.rs"]
mod release_templates;
#[path = "release_workflow.rs"]
mod release_workflow;
#[path = "release_yaml.rs"]
mod release_yaml;

const GROUPS: [(&str, &str, &str, &str); 5] = [
    (
        "Release binaries",
        "devscout-<os_name>-<arch><ext>",
        "artifact",
        "Stable",
    ),
    (
        "Release checksums",
        "devscout-<os_name>-<arch><ext>.sha256",
        "format",
        "Stable",
    ),
    (
        "Release signatures",
        "devscout-<os_name>-<arch><ext>.sigstore.json",
        "format",
        "Stable",
    ),
    (
        "Release SBOM",
        "devscout-sbom.cdx.json",
        "format",
        "Preview",
    ),
    (
        "Release support matrix",
        "support-matrix.json",
        "format",
        "Stable",
    ),
];

pub(super) fn visible_markdown(source: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<(char, usize)> = None;
    let mut comment = false;
    for line in source.lines() {
        let mut visible = String::new();
        let mut rest = line;
        loop {
            if comment {
                if let Some((_, after)) = rest.split_once("-->") {
                    rest = after;
                    comment = false;
                } else {
                    break;
                }
            } else if let Some((before, after)) = rest.split_once("<!--") {
                visible.push_str(before);
                rest = after;
                comment = true;
            } else {
                visible.push_str(rest);
                break;
            }
        }
        let trimmed = visible.trim_start();
        let marker = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        let width = marker
            .map(|m| trimmed.chars().take_while(|c| *c == m).count())
            .unwrap_or(0);
        if let Some((m, n)) = fence {
            if marker == Some(m) && width >= n && trimmed[width..].trim().is_empty() {
                fence = None;
            }
            out.push('\n');
        } else if width >= 3 {
            fence = Some((marker.unwrap(), width));
            out.push('\n');
        } else {
            out.push_str(&visible);
            out.push('\n');
        }
    }
    out
}

fn unique<'a>(
    rows: &'a [TierRow],
    identity: &str,
    kind: &str,
    tier: &str,
) -> Result<&'a TierRow, String> {
    let matches: Vec<_> = rows
        .iter()
        .filter(|r| r.surface.replace('`', "") == identity)
        .collect();
    if matches.len() != 1 {
        let reason = if matches.is_empty() {
            "missing"
        } else {
            "duplicate"
        };
        let locations = matches
            .iter()
            .map(|r| r.location.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "stability.md: `{identity}` {reason}; requires one row, found {}; candidates: {locations}",
            matches.len()
        ));
    }
    let row = matches[0];
    if row.kind != kind || row.tier != tier {
        return Err(format!(
            "{}: `{identity}` wrong kind/tier; expected {tier} {kind}",
            row.location
        ));
    }
    Ok(row)
}

fn promises(rows: &[TierRow]) -> Result<(), String> {
    let census = unique(rows, "init census label text", "output", "Preview")?;
    for phrase in [
        "language",
        "supporting-input",
        "for people to read",
        "scripts should not parse",
        "Human text output",
    ] {
        if !census.note.contains(phrase) {
            return Err(format!(
                "{}: census note missing `{phrase}`",
                census.location
            ));
        }
    }
    let support = unique(
        rows,
        "Release support matrix: support-matrix.json",
        "format",
        "Stable",
    )?;
    for phrase in [
        "](support-matrix.md#the-data-file)",
        "keys may be added without a schema bump",
        "renaming",
        "removing",
        "changing the meaning",
        "requires a `schema_version` bump",
        "independent",
        "release `version`",
        "query-answer schema version",
    ] {
        if !support.note.contains(phrase) {
            return Err(format!(
                "{}: support-matrix compatibility note missing `{phrase}`",
                support.location
            ));
        }
    }
    Ok(())
}

#[derive(Debug)]
pub(super) struct CoverageReport {
    pub assets: BTreeSet<String>,
}

fn group_names(pattern: &str, inventory: &release_workflow::Inventory) -> BTreeSet<String> {
    if let Some(suffix) = pattern.strip_prefix("devscout-<os_name>-<arch><ext>") {
        inventory
            .binaries
            .iter()
            .map(|name| format!("{name}{suffix}"))
            .collect()
    } else {
        BTreeSet::from([pattern.to_string()])
    }
}

fn check(workflow: &str, policy: &str) -> Result<CoverageReport, String> {
    let inventory = release_workflow::extract(workflow)?;
    let (rows, errors) = tier_rows(policy);
    if !errors.is_empty() {
        return Err(format!("stability.md: {}", errors.join("\n")));
    }
    for (prefix, pattern, kind, tier) in GROUPS {
        unique(&rows, &format!("{prefix}: {pattern}"), kind, tier).map_err(|error| {
            let names = group_names(pattern, &inventory);
            let declarations: Vec<_> = inventory
                .assets
                .iter()
                .filter(|(name, _)| names.contains(*name))
                .map(|(name, location)| format!("{location}: asset `{name}`"))
                .collect();
            format!("{error}\n{}", declarations.join("\n"))
        })?;
    }
    promises(&rows)?;
    let mut claimed: BTreeMap<String, String> = BTreeMap::new();
    for row in &rows {
        if !row.surface.starts_with("Release ") {
            continue;
        }
        let (prefix, cell) = row.surface.split_once(": ").ok_or_else(|| {
            format!(
                "{}: malformed release declaration `{}`",
                row.location, row.surface
            )
        })?;
        let pattern = cell
            .strip_prefix('`')
            .and_then(|s| s.strip_suffix('`'))
            .filter(|s| !s.contains('`'))
            .ok_or_else(|| {
                format!(
                    "{}: expected one backticked pattern in `{}`",
                    row.location, row.surface
                )
            })?;
        let names = if let Some((_, expected, _, _)) =
            GROUPS.iter().find(|(p, _, _, _)| *p == prefix)
        {
            if pattern != *expected {
                return Err(format!("{}: unsupported pattern `{pattern}`", row.location));
            }
            group_names(pattern, &inventory)
        } else if prefix == "Release asset" && ["artifact", "format"].contains(&row.kind.as_str()) {
            let name =
                release_shell::basename(pattern).map_err(|e| format!("{}: {e}", row.location))?;
            if name != pattern {
                return Err(format!("{}: pattern must be a basename", row.location));
            }
            BTreeSet::from([name])
        } else {
            return Err(format!(
                "{}: unsupported release declaration `{}`",
                row.location, row.surface
            ));
        };
        for name in names {
            if let Some(previous) = claimed.insert(name.clone(), row.location.clone()) {
                return Err(format!(
                    "{}: overlapping asset `{name}` also at {previous}",
                    row.location
                ));
            }
        }
    }
    let mut missing = Vec::new();
    for (name, location) in &inventory.assets {
        if !claimed.contains_key(name) {
            missing.push(format!(
                "{location}: asset `{name}` has no suitable tier row"
            ));
        }
    }
    if !missing.is_empty() {
        missing.sort();
        return Err(missing.join("\n"));
    }
    Ok(CoverageReport {
        assets: inventory.assets.into_keys().collect(),
    })
}

pub(super) fn coverage(workflow: &str, policy: &str) -> Result<CoverageReport, Vec<String>> {
    check(workflow, policy).map_err(|e| vec![format!("release asset policy refused: {e}")])
}

fn read(path: &str) -> Result<String, Vec<String>> {
    std::fs::read_to_string(super::manifest_dir().join(path))
        .map_err(|e| vec![format!("release asset policy refused: {path}: {e}")])
}

fn real() -> (String, String) {
    (
        read(".github/workflows/release.yml").unwrap(),
        read("docs/reference/stability.md").unwrap(),
    )
}
