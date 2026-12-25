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
