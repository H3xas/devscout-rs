use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) mod claim;
pub(crate) mod cleanup;
mod identity;
mod metadata;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndexStore {
    pub(crate) root: PathBuf,
    pub(crate) admin: Option<PathBuf>,
    pub(crate) common: Option<PathBuf>,
    pub(crate) directory: PathBuf,
}

pub(crate) fn unreadable() -> io::Error {
    io::Error::other("unreadable worktree metadata")
}

/// A path of the index that the operating system refused to change.
#[derive(Debug)]
struct Unwritable {
    path: PathBuf,
    error: io::Error,
}

impl std::fmt::Display for Unwritable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = crate::printable::path(&self.path);
        write!(f, "cannot write {path}: {}", self.error)
    }
}

impl std::error::Error for Unwritable {}

/// Names the path in an error of the operating system. A refusal of this crate
/// already says what is wrong and passes unchanged.
pub(crate) fn unwritable(path: &Path, error: io::Error) -> io::Error {
    if error.raw_os_error().is_none() {
        return error;
    }
    let path = path.to_path_buf();
    io::Error::new(error.kind(), Unwritable { path, error })
}

/// Adds the command that `map` has to repeat to an [`unwritable`] error.
pub(crate) fn with_map_command(error: io::Error) -> io::Error {
    if !error
        .get_ref()
        .is_some_and(|inner| inner.is::<Unwritable>())
    {
        return error;
    }
    let text = format!("{error} — correct this, then run `devscout map`");
    io::Error::new(error.kind(), text)
}

/// Writes one file of the index, and creates its folder.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(folder)
        .and_then(|()| crate::atomic_file::replace(path, bytes))
        .map_err(|error| unwritable(path, error))
}

/// Removes one file of the index, if it is there.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(unwritable(path, error)),
        _ => Ok(()),
    }
}

impl IndexStore {
    pub(crate) fn resolve(root: &Path) -> io::Result<Self> {
        let root = fs::canonicalize(root).map_err(|_| unreadable())?;
        let admin = metadata::admin(&root)?;
        let common = admin.as_deref().map(metadata::common).transpose()?;
        if let (Some(admin), Some(common)) = (&admin, &common) {
            metadata::association(&root, admin, common)?;
        }
        let directory = match &admin {
            Some(admin) => admin
                .join(crate::layout::SCOUT_DIR)
                .join(crate::layout::INDEX_DIR),
            None => root.join(crate::layout::FALLBACK_DIR),
        };
        let store = Self {
            root,
            admin,
            common,
            directory,
        };
        store.check_namespace()?;
        Ok(store)
    }

    pub(crate) fn check_namespace(&self) -> io::Result<()> {
        if let Some(admin) = &self.admin {
            metadata::optional_directory(&admin.join(crate::layout::SCOUT_DIR))?;
        }
        metadata::optional_directory(&self.directory)?;
        metadata::optional_directory(&self.directory.join(crate::layout::GRAPH_DIR))?;
        Ok(())
    }

    pub(crate) fn create(&self) -> io::Result<()> {
        self.check_namespace()?;
        fs::create_dir_all(&self.directory)?;
        self.check_namespace()
    }

    #[cfg(test)]
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    pub(crate) fn revalidate(&self) -> io::Result<()> {
        if Self::resolve(&self.root)? != *self {
            return Err(unreadable());
        }
        Ok(())
    }
}

pub(crate) fn directory(root: &Path) -> io::Result<PathBuf> {
    let store = IndexStore::resolve(root)?;
    Ok(if store.admin.is_some() {
        store.directory
    } else {
        root.join(crate::layout::FALLBACK_DIR)
    })
}

#[cfg(test)]
mod tests;
