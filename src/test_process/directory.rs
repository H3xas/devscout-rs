use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::TestScope;

pub(super) struct Owner {
    pub(super) root: PathBuf,
    scope: TestScope,
    _parents: Vec<Arc<Owner>>,
}

pub(super) fn remove(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if path.exists() {
        prepare_remove(path)
            .map_err(|e| format!("test-temp-cleanup-failed: {}: {e}", path.display()))?;
    }
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("test-temp-cleanup-failed: {}: {e}", path.display())),
    }
}

#[cfg(windows)]
fn prepare_remove(path: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_attributes() & 0x400 != 0 {
        return Ok(());
    }
    if metadata.is_dir() {
        for entry in std::fs::read_dir(path)? {
            prepare_remove(&entry?.path())?;
        }
    }
    if metadata.permissions().readonly() {
        let mut permissions = metadata.permissions();
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

impl Drop for Owner {
    fn drop(&mut self) {
        let mut state = self.scope.state.lock().unwrap();
        state.live -= 1;
        if state.blocked {
            eprintln!("test-temp-resource-retained: {}", self.root.display());
        } else if self.scope.inputs.keep_failed && !state.finished {
            state.pending.push(self.root.clone());
        } else if let Err(e) = remove(&self.root) {
            eprintln!("{e}");
            state.errors.push(e);
        }
    }
}

#[derive(Clone)]
pub struct TestPath {
    path: PathBuf,
    _owner: Arc<Owner>,
}

impl std::fmt::Debug for TestPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.path.fmt(f)
    }
}
impl Deref for TestPath {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.path
    }
}
impl AsRef<Path> for TestPath {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}
impl AsRef<OsStr> for TestPath {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}
impl PartialEq for TestPath {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}
impl Eq for TestPath {}
impl PartialEq<PathBuf> for TestPath {
    fn eq(&self, other: &PathBuf) -> bool {
        self.path == *other
    }
}
impl PartialEq<TestPath> for PathBuf {
    fn eq(&self, other: &TestPath) -> bool {
        *self == other.path
    }
}
impl std::hash::Hash for TestPath {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}
impl PartialOrd for TestPath {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TestPath {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.path.cmp(&other.path)
    }
}
impl TestPath {
    pub(super) fn shares_owner(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self._owner, &other._owner)
    }
    pub(super) fn from_owner(owner: Arc<Owner>) -> Self {
        Self {
            path: owner.root.clone(),
            _owner: owner,
        }
    }
    pub fn join(&self, path: impl AsRef<Path>) -> Self {
        Self {
            path: self.path.join(path),
            _owner: self._owner.clone(),
        }
    }
    pub fn canonicalize(&self) -> std::io::Result<Self> {
        Ok(Self {
            path: without_verbatim_prefix(self.path.canonicalize()?),
            _owner: self._owner.clone(),
        })
    }
    pub fn to_path_buf(&self) -> Self {
        self.clone()
    }
    pub fn as_path(&self) -> &Path {
        &self.path
    }
}

/// Windows canonical paths start with `\\?\`, a spelling that Git and shells
/// refuse and that no caller types. Fixtures hand out the ordinary drive path.
#[cfg(windows)]
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    use std::path::{Component, Prefix};
    match (path.components().next(), path.to_str()) {
        (Some(Component::Prefix(prefix)), Some(text))
            if matches!(prefix.kind(), Prefix::VerbatimDisk(_)) =>
        {
            PathBuf::from(&text[4..])
        }
        _ => path,
    }
}

#[cfg(not(windows))]
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

pub fn claim_dir(wanted: impl AsRef<Path>) -> TestPath {
    let wanted = wanted.as_ref().to_path_buf();
    let scope = TestScope::current();
    let parent = wanted.parent().and_then(|p| p.canonicalize().ok());
    let root = scope.inputs.root.canonicalize().unwrap_or_else(|e| {
        panic!(
            "test-temp-input-invalid: {}: {e}",
            scope.inputs.root.display()
        )
    });
    assert!(
        wanted.is_absolute()
            && wanted.file_name().is_some()
            && parent.as_ref().is_some_and(|p| p.starts_with(&root)),
        "test-temp-input-invalid: claim is outside the test root: {}",
        wanted.display()
    );
    let name = wanted.file_name().unwrap_or_default().to_os_string();
    for attempt in 0..10_000u32 {
        let candidate = if attempt == 0 {
            wanted.clone()
        } else {
            let mut name = name.clone();
            name.push(format!("-{attempt}"));
            wanted.with_file_name(name)
        };
        match std::fs::create_dir(&candidate) {
            Ok(()) => {
                let canonical = parent
                    .as_ref()
                    .unwrap()
                    .join(candidate.file_name().unwrap());
                let parents = TestScope::active_paths()
                    .into_iter()
                    .filter(|p| {
                        p._owner
                            .root
                            .canonicalize()
                            .is_ok_and(|root| canonical != root && canonical.starts_with(root))
                    })
                    .map(|p| p._owner)
                    .collect();
                let owner = Arc::new(Owner {
                    root: candidate,
                    scope: scope.clone(),
                    _parents: parents,
                });
                let mut state = scope.state.lock().unwrap();
                state.live += 1;
                state.owners.push(Arc::downgrade(&owner));
                return TestPath::from_owner(owner);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("test-temp-create-failed: {}: {e}", candidate.display()),
        }
    }
    panic!(
        "test-temp-create-failed: no free name for {}",
        wanted.display()
    );
}

pub fn fresh_dir(_label: &str) -> TestPath {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let scope = TestScope::current();
    let root = &scope.inputs.root;
    let name = format!(
        "ds-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    claim_dir(root.join(name))
}
