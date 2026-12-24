//! The query side of freshness: one validation per invocation, bracketing the
//! artifacts the answer was read from.
//!
//! [`begin`] snapshots the record *before* the calling verb opens `graph.json`
//! or `manifest.json`; [`Begin::finish`] re-reads the record and re-stats both
//! artifacts *after* the answer is built. A `map` that lands in between changes
//! the generation or the identities, and the answer reports
//! `index-changed` rather than certifying a graph it did not read.
//!
//! Validation is bounded by three constants -- [`STATUS_ENTRY_CAP`],
//! [`CANDIDATE_PATH_CAP`] and [`CANDIDATE_BYTE_CAP`] -- rather than a wall-clock
//! deadline, so one tree gets the same answer on every machine. Past a cap the
//! state is `unknown` with `validation-budget`: an answer that cannot be
//! verified is never reported as verified.
//!
//! A candidate path is compared by its bytes, never by size or modification
//! time. The size read here is a budget estimate only; the digest decides.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::graph::{graph_json_path, GraphEvidence};
use crate::layout;

use super::record::{
    self, ArtifactIdentity, DigestTable, Record, RecordState, RECORD_FORMAT, RECORD_VERSION,
};
use super::relevance;
use super::status::{git_status_paths, scope_pathspecs, StatusError, STATUS_ENTRY_CAP};
use super::{index_changed_line, nested_repository_line, FreshnessState, UnknownReason};
use super::{other_worktree_line, repo_id, stale_line, uncertifiable_line, validation_budget_line};

/// The most candidate paths one validation will hash.
pub const CANDIDATE_PATH_CAP: usize = 2_048;

/// The most candidate bytes one validation will read.
pub const CANDIDATE_BYTE_CAP: u64 = 16 * 1024 * 1024;

/// The freshness verdict plus the one stderr line that belongs to it.
///
/// The two travel together because they must come from the same validation:
/// `stderr` and `--json` describe one reading of one moment, never two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validation {
    /// What `--json` reports as `freshness`.
    pub state: FreshnessState,
    /// The stderr line for this verdict, `None` when stderr stays silent.
    pub warning: Option<String>,
}

/// A validation opened before the calling verb reads its artifacts.
pub struct Begin {
    root: PathBuf,
    // The worktree the query was asked from, by its Git administrative
    // directory. `None` when the invocation directory has no `.git` ancestor.
    asking: Option<String>,
    // The repository the query was asked from, when `root` only surrounds it.
    nested: Option<PathBuf>,
    snapshot: RecordState,
    record_identity: Option<ArtifactIdentity>,
    graph_identity: Option<ArtifactIdentity>,
    manifest_identity: Option<ArtifactIdentity>,
    opening_changed: bool,
}

/// Snapshots the record and resolves the asking worktree. Does no Git work.
#[must_use]
pub fn begin(root: &Path, invocation_dir: &Path) -> Begin {
    let repository = crate::repo::find_repo_root(invocation_dir);
    let asking = repository.as_deref().and_then(record::owner_of);
    let nested = repository.filter(|r| r != root && r.starts_with(root));
    let record_identity = record::record_path(root)
        .ok()
        .and_then(|p| ArtifactIdentity::of(&p));
    let snapshot = record::read_record(root);
    let graph_identity = graph_json_path(root)
        .ok()
        .and_then(|p| ArtifactIdentity::of(&p));
    let manifest_identity = manifest_artifact_path(root)
        .ok()
        .and_then(|p| ArtifactIdentity::of(&p));
    let opening_changed = record_identity
        != record::record_path(root)
            .ok()
            .and_then(|p| ArtifactIdentity::of(&p));
    Begin {
        root: root.to_path_buf(),
        asking,
        nested,
        snapshot,
        record_identity,
        graph_identity,
        manifest_identity,
        opening_changed,
    }
}

fn unknown(reason: UnknownReason, warning: Option<String>) -> Validation {
    Validation {
        state: FreshnessState::Unknown { reason },
        warning,
    }
}

impl Begin {
    /// A reference to the root this validation was opened for.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The asking worktree's identity.
    #[must_use]
    pub fn asking(&self) -> Option<&str> {
        self.asking.as_deref()
    }

    /// Runs the validation, once per invocation.
    #[must_use]
    pub fn finish(&self) -> Validation {
        self.finish_with(
            || crate::graph::read_graph_observed(&self.root).1,
            || {
                let manifest = crate::manifest::read_manifest(&self.root).ok().flatten();
                manifest.is_some_and(|value| crate::manifest::has_current_paths(&value))
            },
            &mut BTreeSet::new(),
        )
    }

    /// [`Begin::finish`] over the graph and the manifest that the call has
    /// already read. `manifest_current` says whether that manifest is usable.
    /// `changed` receives the files that a stale verdict counts.
    pub(crate) fn finish_with(
        &self,
        graph: impl FnOnce() -> GraphEvidence,
        manifest_current: impl FnOnce() -> bool,
        changed: &mut BTreeSet<String>,
    ) -> Validation {
        let id = repo_id(&self.root);
        let published = match self.certifiable_record(&id) {
            Ok(record) => record,
            Err(validation) => return validation,
        };

        let result = self.validate_published(&published, &id, graph, manifest_current, changed);
        if self.observed_change() {
            return unknown(UnknownReason::IndexChanged, Some(index_changed_line(&id)));
        }
        result
    }

    /// Whether the record or answer artifacts moved across this observation bracket.
    pub(crate) fn observed_change(&self) -> bool {
        self.opening_changed
            || self.record_identity
                != record::record_path(&self.root)
                    .ok()
                    .and_then(|p| ArtifactIdentity::of(&p))
            || self.snapshot != record::read_record(&self.root)
            || self.graph_identity
                != graph_json_path(&self.root)
                    .ok()
                    .and_then(|p| ArtifactIdentity::of(&p))
            || self.manifest_identity
                != manifest_artifact_path(&self.root)
                    .ok()
                    .and_then(|p| ArtifactIdentity::of(&p))
    }

    fn validate_published(
        &self,
        published: &Record,
        id: &str,
        graph: impl FnOnce() -> GraphEvidence,
        manifest_current: impl FnOnce() -> bool,
        changed: &mut BTreeSet<String>,
    ) -> Validation {
        let root = self.root.as_path();
        if self.graph_identity != published.artifacts.graph
            || self.manifest_identity != published.artifacts.manifest
        {
            return unknown(UnknownReason::NoIndexState, Some(uncertifiable_line(id)));
        }
        let Some(head) = crate::manifest::git_head(root) else {
            return unknown(UnknownReason::GitUnavailable, None);
        };

        let candidates = match self.candidates(root, published, id) {
            Ok(candidates) => candidates,
            Err(validation) => return validation,
        };

        let digests = match record::read_digests_strict(root) {
            Ok(table) if table.generation == published.generation => table,
            Err(record::DigestReadError::Changed) => {
                return unknown(UnknownReason::IndexChanged, Some(index_changed_line(id)));
            }
            _ => {
                return unknown(
                    UnknownReason::DigestTableUnavailable,
                    Some(uncertifiable_line(id)),
                );
            }
        };
        let graph = graph();
        if graph.changed
            || graph
                .identity
                .is_some_and(|identity| Some(identity) != self.graph_identity)
        {
            return unknown(UnknownReason::IndexChanged, Some(index_changed_line(id)));
        }
        if !graph.admitted || graph.identity.is_none() || !manifest_current() {
            return unknown(UnknownReason::NoIndexState, Some(uncertifiable_line(id)));
        }

        match changed_candidates(root, published, &candidates, &digests) {
            Ok(files) => *changed = files,
            Err(validation) => return validation,
        }
        let changed_files = changed.len();

        let indexed_head = published.indexed_head.clone().unwrap_or_default();
        if published.indexed_head.as_deref() == Some(head.as_str()) && changed_files == 0 {
            Validation {
                state: FreshnessState::Fresh,
                warning: None,
            }
        } else {
            Validation {
                warning: Some(stale_line(id, &indexed_head, &head, changed_files)),
                state: FreshnessState::Stale {
                    indexed_head,
                    current_head: head,
                    changed_files,
                },
            }
        }
    }

    // The record arms that decide before any Git work: nothing to certify, a
    // record that cannot certify, a run in flight, or an index another worktree
    // published.
    fn certifiable_record(&self, id: &str) -> Result<Record, Validation> {
        let root = self.root.as_path();
        let published: Record = match &self.snapshot {
            RecordState::Missing => return Err(unknown(UnknownReason::NoIndexState, None)),
            RecordState::Uncertifiable => {
                return Err(unknown(
                    UnknownReason::NoIndexState,
                    Some(uncertifiable_line(id)),
                ))
            }
            RecordState::InProgress(_) => {
                return Err(unknown(
                    UnknownReason::IndexChanged,
                    Some(index_changed_line(id)),
                ))
            }
            RecordState::Published(record) => record.as_ref().clone(),
        };

        // The asking worktree, this root's own worktree and the record's owner
        // must all be the same worktree: any other answer here would certify
        // bytes this worktree never indexed.
        let owner = Some(published.owner.as_str());
        let root_owns = record::owner_of(root).as_deref() == owner;
        if !root_owns || self.asking.as_deref() != owner {
            let line = match &self.nested {
                Some(nested) if root_owns => nested_repository_line(root, nested),
                _ => other_worktree_line(id),
            };
            return Err(unknown(UnknownReason::OtherWorktree, Some(line)));
        }
        Ok(published)
    }

    // The candidate set: everything the status read reports that could
    // invalidate the index, plus everything the run itself recorded as already
    // changed.
    fn candidates(
        &self,
        root: &Path,
        published: &Record,
        id: &str,
    ) -> Result<BTreeSet<String>, Validation> {
        let status =
            match git_status_paths(root, &status_pathspecs(published), Some(STATUS_ENTRY_CAP)) {
                Ok(paths) => paths,
                Err(StatusError::GitUnavailable) => {
                    return Err(unknown(UnknownReason::GitUnavailable, None))
                }
                Err(StatusError::BudgetExceeded) => {
                    return Err(unknown(
                        UnknownReason::ValidationBudget,
                        Some(validation_budget_line(id)),
                    ))
                }
            };

        // A path the record and the digest table cannot name has no bytes to
        // compare, so a relevant-shaped one keeps the base answer: `unknown`
        // with `git-unavailable`. Judging it here, before the candidate cap,
        // keeps the answer independent of how many other paths also changed.
        // An irrelevant-shaped one compares with nothing the index reads, so
        // it is dropped and freshness follows from the UTF-8 paths.
        if status
            .lossy
            .iter()
            .any(|p| relevance::is_watched_non_utf8(p, &published.scope, &published.config_inputs))
        {
            return Err(unknown(UnknownReason::GitUnavailable, None));
        }

        let mut candidates: BTreeSet<String> = status
            .utf8
            .iter()
            .chain(status.native.iter())
            .filter(|p| relevance::is_watched(p, &published.scope, &published.config_inputs))
            .cloned()
            .collect();
        candidates.extend(published.dirty_at_map.clone().unwrap_or_default());
        // Git can report a new symlink ancestor instead of the missing lookup beneath it.
        candidates.extend(
            published
                .config_inputs
                .iter()
                .filter(|(_, digest)| digest.as_str() == record::MISSING_INPUT)
                .map(|(path, _)| path.clone()),
        );
        if candidates.len() > CANDIDATE_PATH_CAP {
            return Err(unknown(
                UnknownReason::ValidationBudget,
                Some(validation_budget_line(id)),
            ));
        }
        Ok(candidates)
    }
}

// The candidates that differ from the bytes the record certifies, inside the
// byte cap.
fn changed_candidates(
    root: &Path,
    published: &Record,
    candidates: &BTreeSet<String>,
    digests: &DigestTable,
) -> Result<BTreeSet<String>, Validation> {
    let mut estimated_bytes: u64 = 0;
    for candidate in candidates {
        if recorded_digest(published, digests, candidate)
            .is_some_and(|digest| digest == record::MISSING_INPUT)
        {
            continue;
        }
        if let Ok(meta) =
            crate::repo_path::source_path(root, candidate).and_then(fs::symlink_metadata)
        {
            if meta.is_file() {
                estimated_bytes = estimated_bytes.saturating_add(meta.len());
            }
        }
    }
    if estimated_bytes > CANDIDATE_BYTE_CAP {
        return Err(budget(published, root));
    }

    let reads: Vec<CandidateRead> = candidates
        .par_iter()
        .map(|candidate| {
            let missing = recorded_digest(published, digests, candidate)
                .is_some_and(|digest| digest == record::MISSING_INPUT);
            read_candidate(root, candidate, missing)
        })
        .collect();

    let read_bytes: u64 = reads
        .iter()
        .filter_map(|read| read.bytes)
        .fold(0u64, u64::saturating_add);
    if read_bytes > CANDIDATE_BYTE_CAP {
        return Err(budget(published, root));
    }

    Ok(reads
        .into_iter()
        .filter(|read| differs(recorded_digest(published, digests, &read.path), read))
        .map(|read| read.path)
        .collect())
}

// Whether a candidate's bytes now differ from what the record holds for it.
fn differs(recorded: Option<&String>, read: &CandidateRead) -> bool {
    match recorded {
        // An absent lookup is invalidated by any present or unsafe path component.
        Some(expected) if expected == record::MISSING_INPUT => !read.absent,
        // Not readable at map time: it changed once it reads or is gone.
        Some(expected) if expected == record::UNREADABLE_INPUT => {
            read.digest.is_some() || !read.regular
        }
        Some(expected) => match (&read.digest, read.regular) {
            (Some(digest), true) => digest != expected,
            // Recorded, but no longer a regular file.
            _ => true,
        },
        // Never recorded: a file that is there now was added.
        None => read.regular,
    }
}

fn budget(published: &Record, root: &Path) -> Validation {
    let _ = published;
    unknown(
        UnknownReason::ValidationBudget,
        Some(validation_budget_line(&repo_id(root))),
    )
}

/// The manifest artifact's path, matching `manifest.json`'s own resolution
/// beside the record.
pub fn manifest_artifact_path(root: &Path) -> std::io::Result<PathBuf> {
    Ok(record::state_dir(root)?.join(layout::MANIFEST_FILE))
}

// The pathspecs a query's status read covers: the published scope, every
// configuration input the ancestor scan can reach, and every configuration
// input this run actually recorded -- which catches a recorded input sitting
// outside the scope's own pathspecs.
fn status_pathspecs(published: &Record) -> Vec<String> {
    let mut specs = scope_pathspecs(&published.scope);
    specs.extend(relevance::config_pathspecs(&published.scope));
    specs.extend(relevance::input_pathspecs(
        &published.scope,
        published.config_inputs.keys(),
    ));
    specs
}

// A configuration input's digest is of the bytes its reader parsed, so it wins
// over the indexed digest of the same file. An input shape the run did not read
// falls back to the indexed digest, which an in-scope `tsconfig.json` has.
fn recorded_digest<'a>(
    published: &'a Record,
    digests: &'a DigestTable,
    rel: &str,
) -> Option<&'a String> {
    published
        .config_inputs
        .get(rel)
        .or_else(|| digests.files.get(rel))
}

struct CandidateRead {
    path: String,
    digest: Option<String>,
    bytes: Option<u64>,
    regular: bool,
    absent: bool,
}

fn read_candidate(root: &Path, rel: &str, missing: bool) -> CandidateRead {
    if missing {
        return CandidateRead {
            path: rel.to_string(),
            digest: None,
            bytes: None,
            regular: false,
            absent: lookup_is_absent(root, rel),
        };
    }
    let Ok(path) = crate::repo_path::source_path(root, rel) else {
        return CandidateRead {
            path: rel.to_string(),
            digest: None,
            bytes: None,
            regular: false,
            absent: false,
        };
    };
    let regular = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
    match crate::repo_path::read_regular(&path) {
        Ok(bytes) => CandidateRead {
            path: rel.to_string(),
            bytes: Some(bytes.len() as u64),
            digest: Some(record::sha256_hex(&bytes)),
            regular,
            absent: false,
        },
        Err(_) => CandidateRead {
            path: rel.to_string(),
            digest: None,
            bytes: None,
            regular,
            absent: false,
        },
    }
}

fn lookup_is_absent(root: &Path, rel: &str) -> bool {
    let mut path = root.to_path_buf();
    let mut parts = Path::new(rel).components().peekable();
    while let Some(part) = parts.next() {
        let std::path::Component::Normal(name) = part else {
            return false;
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() && parts.peek().is_some() => {}
            Ok(_) => return false,
            Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
        }
    }
    false
}

/// Whether a record parses as this build's published shape, used by tests and
/// the hook gate to state the format they expect.
#[must_use]
pub fn is_published_format(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| {
            Some(
                v.get("format")?.as_str()? == RECORD_FORMAT
                    && v.get("version")?.as_u64()? == u64::from(RECORD_VERSION)
                    && v.get("state")?.as_str()? == "published",
            )
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_are_the_documented_values() {
        crate::test_process::run_test(None, || {
            assert_eq!(STATUS_ENTRY_CAP, 5_000);
            assert_eq!(CANDIDATE_PATH_CAP, 2_048);
            assert_eq!(CANDIDATE_BYTE_CAP, 16 * 1024 * 1024);
        })
    }

    #[test]
    fn a_missing_record_opens_and_finishes_silently() {
        crate::test_process::run_test(None, || {
            let dir = crate::test_process::fresh_dir("scout-validate-empty");
            let begin = begin(&dir, &dir);
            let validation = begin.finish();
            assert_eq!(
                validation.state,
                FreshnessState::Unknown {
                    reason: UnknownReason::NoIndexState
                }
            );
            assert!(validation.warning.is_none());
        })
    }

    #[test]
    fn a_map_between_begin_and_finish_reports_index_changed() {
        crate::test_process::run_test(None, || {
            let dir = crate::test_process::fresh_dir("scout-validate-bracket");
            let git = |args: &[&str]| {
                let out = crate::test_process::git_command()
                    .args(args)
                    .env("GIT_AUTHOR_NAME", "devscout-test")
                    .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
                    .env("GIT_COMMITTER_NAME", "devscout-test")
                    .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
                    .current_dir(&dir)
                    .output()
                    .expect("git must be installed");
                assert!(out.status.success(), "git {args:?}: {out:?}");
                String::from_utf8(out.stdout).unwrap().trim().to_string()
            };
            git(&["init", "-q", "."]);
            fs::write(dir.join("a.cs"), "class A {}\n").unwrap();

            let scope = vec![".".to_string()];
            let opts = crate::mapcmd::MapOptions::default();
            git(&["add", "-A"]);
            let tree = git(&["write-tree"]);
            let sha = git(&["commit-tree", &tree, "-m", "init"]);
            git(&["update-ref", "refs/heads/main", &sha]);
            // `git init` names its first branch from configuration, which differs between machines.
            git(&["symbolic-ref", "HEAD", "refs/heads/main"]);

            crate::mapcmd::map_repo(&dir, &scope, opts.clone()).unwrap();

            let begin = begin(&dir, &dir);
            // A second run publishes a new generation while the answer is built.
            crate::mapcmd::map_repo(&dir, &scope, opts).unwrap();

            assert_eq!(
                begin.finish().state,
                FreshnessState::Unknown {
                    reason: UnknownReason::IndexChanged
                }
            );
        })
    }

    fn read(digest: Option<&str>, regular: bool) -> CandidateRead {
        CandidateRead {
            path: "config/base.json".to_string(),
            digest: digest.map(str::to_string),
            bytes: None,
            regular,
            absent: !regular,
        }
    }

    #[test]
    fn ts_config_inputs_ac_4_a_marker_reads_as_changed_only_when_the_file_changes() {
        crate::test_process::run_test(None, || {
            let missing = record::MISSING_INPUT.to_string();
            let unreadable = record::UNREADABLE_INPUT.to_string();
            let recorded = "ab".to_string();
            assert!(differs(Some(&missing), &read(Some("cd"), true)), "created");
            assert!(
                !differs(Some(&missing), &read(None, false)),
                "still missing"
            );
            assert!(
                differs(Some(&unreadable), &read(Some("cd"), true)),
                "readable now"
            );
            assert!(differs(Some(&unreadable), &read(None, false)), "gone");
            assert!(
                !differs(Some(&unreadable), &read(None, true)),
                "still unreadable"
            );
            assert!(!differs(Some(&recorded), &read(Some("ab"), true)));
            assert!(differs(Some(&recorded), &read(Some("cd"), true)));
            assert!(differs(Some(&recorded), &read(None, false)), "removed");
            assert!(differs(None, &read(Some("cd"), true)), "added");
            assert!(!differs(None, &read(None, false)));
        })
    }

    #[test]
    fn the_published_format_probe_rejects_the_legacy_shape() {
        crate::test_process::run_test(None, || {
            assert!(is_published_format(
                r#"{"format":"devscout-index-state","version":3,"state":"published"}"#
            ));
            assert!(!is_published_format(r#"{"head":"abc"}"#));
        })
    }
}
