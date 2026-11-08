//! One immutable byte observation per project configuration path and map generation.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path};
use std::sync::Arc;

use crate::freshness::record::{sha256_hex, MISSING_INPUT, UNREADABLE_INPUT};
use crate::walk::{Ignored, SKIP_DIRS};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Observation {
    Bytes(Arc<[u8]>),
    Missing,
    Unreadable,
    Excluded,
}

pub(crate) struct ProjectInputSnapshot<'a> {
    root: &'a Path,
    ignored: Ignored,
    reads: BTreeMap<String, Observation>,
    required: BTreeSet<String>,
    evaluation_reads: BTreeSet<String>,
    evaluation_policy: BTreeMap<String, bool>,
    required_policy: BTreeSet<String>,
}

impl<'a> ProjectInputSnapshot<'a> {
    pub(crate) fn new(root: &'a Path) -> io::Result<Self> {
        let ignored = Ignored::for_scope(root, &[".".into()]).map_err(io::Error::other)?;
        Ok(Self {
            root,
            ignored,
            reads: BTreeMap::new(),
            required: BTreeSet::new(),
            evaluation_reads: BTreeSet::new(),
            evaluation_policy: BTreeMap::new(),
            required_policy: BTreeSet::new(),
        })
    }

    pub(crate) fn root(&self) -> &Path {
        self.root
    }

    pub(crate) fn read(&mut self, rel: &str) -> Observation {
        self.required.insert(rel.into());
        self.cached_read(rel)
    }

    pub(crate) fn read_evaluation(&mut self, rel: &str) -> Observation {
        // Discovery must still read projects when Git cannot classify an evaluator dependency.
        let allowed = *self
            .evaluation_policy
            .entry(rel.into())
            .or_insert_with(|| matches!(Ignored::path_is_ignored(self.root, rel), Ok(false)));
        if !allowed {
            return Observation::Excluded;
        }
        self.evaluation_reads.insert(rel.into());
        self.cached_read(rel)
    }

    pub(crate) fn begin_evaluation(&mut self) {
        self.evaluation_reads.clear();
    }

    pub(crate) fn finish_evaluation(&mut self, _known: bool) {
        for rel in std::mem::take(&mut self.evaluation_reads) {
            if self.reads.get(&rel) != Some(&Observation::Excluded) {
                self.required_policy.insert(rel.clone());
                self.required.insert(rel);
            }
        }
    }

    fn cached_read(&mut self, rel: &str) -> Observation {
        if let Some(read) = self.reads.get(rel) {
            return read.clone();
        }
        let read = self.observe(rel);
        self.reads.insert(rel.to_string(), read.clone());
        read
    }

    fn observe(&self, rel: &str) -> Observation {
        let path = Path::new(rel);
        if rel.is_empty() || path.is_absolute() || self.ignored.covers(rel) {
            return Observation::Excluded;
        }
        let mut abs = self.root.to_path_buf();
        for part in path.components() {
            let Component::Normal(name) = part else {
                return Observation::Excluded;
            };
            if name.to_str().is_some_and(|s| SKIP_DIRS.contains(&s)) {
                return Observation::Excluded;
            }
            abs.push(name);
            match fs::symlink_metadata(&abs) {
                Ok(meta) if meta.file_type().is_symlink() => return Observation::Excluded,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Observation::Unreadable,
            }
        }
        match fs::metadata(&abs) {
            Ok(meta) if !meta.is_file() => Observation::Excluded,
            Ok(_) => match fs::read(abs) {
                Ok(bytes) => Observation::Bytes(bytes.into()),
                Err(_) => Observation::Unreadable,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Observation::Missing,
            Err(_) => Observation::Unreadable,
        }
    }

    pub(crate) fn record(&self, digests: &mut BTreeMap<String, String>) {
        for (rel, read) in self
            .reads
            .iter()
            .filter(|(rel, _)| self.required.contains(*rel))
        {
            let value = match read {
                Observation::Bytes(bytes) => sha256_hex(bytes),
                Observation::Missing => MISSING_INPUT.into(),
                Observation::Unreadable => UNREADABLE_INPUT.into(),
                Observation::Excluded => continue,
            };
            digests.insert(rel.clone(), value);
        }
    }

    pub(crate) fn record_for_map(&self, digests: &mut BTreeMap<String, String>) -> io::Result<()> {
        let mut observed = BTreeMap::new();
        self.record(&mut observed);
        for (path, digest) in &observed {
            if digests.get(path).is_some_and(|other| other != digest) {
                return Err(io::Error::other(format!(
                    "configuration readers disagree about project input: {path}"
                )));
            }
        }
        digests.extend(observed);
        Ok(())
    }

    pub(crate) fn certify(&self) -> io::Result<()> {
        #[cfg(test)]
        run_before_certify(self.root);
        let ignored = Ignored::for_scope(self.root, &[".".into()]).map_err(io::Error::other)?;
        let current = Self {
            root: self.root,
            ignored,
            reads: BTreeMap::new(),
            required: BTreeSet::new(),
            evaluation_reads: BTreeSet::new(),
            evaluation_policy: BTreeMap::new(),
            required_policy: BTreeSet::new(),
        };
        for (rel, read) in self
            .reads
            .iter()
            .filter(|(rel, _)| self.required.contains(*rel))
        {
            let policy_changed = self.required_policy.contains(rel)
                && !matches!(Ignored::path_is_ignored(self.root, rel), Ok(false));
            if policy_changed || *read == Observation::Excluded || current.observe(rel) != *read {
                return Err(io::Error::other(format!(
                    "project input changed or cannot be certified: {rel}"
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "inputs_tests.rs"]
mod tests;

#[cfg(test)]
struct CertificationHook {
    root: std::path::PathBuf,
    callback: Box<dyn FnOnce()>,
}

#[cfg(test)]
thread_local! {
    static BEFORE_CERTIFY: std::cell::RefCell<Option<CertificationHook>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn before_certify(root: &Path, callback: impl FnOnce() + 'static) {
    BEFORE_CERTIFY.with(|hook| {
        *hook.borrow_mut() = Some(CertificationHook {
            root: root.into(),
            callback: Box::new(callback),
        });
    });
}

#[cfg(test)]
fn run_before_certify(root: &Path) {
    let hook = BEFORE_CERTIFY.with(|cell| {
        let mut hook = cell.borrow_mut();
        if hook.as_ref().is_some_and(|hook| hook.root == root) {
            hook.take()
        } else {
            None
        }
    });
    if let Some(hook) = hook {
        (hook.callback)();
    }
}
