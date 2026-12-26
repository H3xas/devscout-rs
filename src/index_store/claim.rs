use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use super::{identity::Identity, metadata, unreadable, unwritable, IndexStore};

pub(crate) struct Claim {
    file: File,
    path: PathBuf,
    directory: Identity,
}

impl Claim {
    pub(crate) fn acquire(store: &IndexStore) -> io::Result<Self> {
        let claim = store
            .create()
            .and_then(|()| Self::open(&store.directory, false))
            .map_err(|error| unwritable(&store.directory, error))?;
        match claim.file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                eprintln!("devscout map: waiting for another map of this worktree to finish");
                claim.file.lock()?;
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
        claim.validate()?;
        store.revalidate()?;
        Ok(claim)
    }

    pub(super) fn try_existing(directory: &Path) -> io::Result<Self> {
        let claim = Self::open(directory, true)?;
        match claim.file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Err(io::ErrorKind::WouldBlock.into()),
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
        claim.validate()?;
        Ok(claim)
    }

    fn open(directory: &Path, exclusive_create: bool) -> io::Result<Self> {
        let identity = Identity::named(directory)?;
        let path = directory.join(crate::layout::MAP_LOCK_FILE);
        let missing = match fs::symlink_metadata(&path) {
            Ok(meta) if metadata::regular(&meta) => false,
            Ok(_) => return Err(unreadable()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(e) => return Err(e),
        };
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).truncate(false);
        if exclusive_create && missing {
            options.create_new(true);
        } else if !exclusive_create {
            options.create(true);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1 | 2 | 4);
            if exclusive_create {
                options.access_mode(0x8000_0000 | 0x4000_0000 | 0x0001_0000);
            }
        }
        let file = options.open(&path)?;
        Ok(Self {
            file,
            path,
            directory: identity,
        })
    }

    pub(super) fn unlink_dead(&self) -> io::Result<()> {
        self.validate()?;
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            use std::os::windows::fs::OpenOptionsExt;
            use std::os::windows::io::AsRawHandle;

            const DELETE: u32 = 0x0001_0000;
            const FILE_READ_ATTRIBUTES: u32 = 0x80;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            const FILE_DISPOSITION_INFO_EX: i32 = 21;
            const FILE_DISPOSITION_DELETE: u32 = 1;
            const FILE_DISPOSITION_POSIX_SEMANTICS: u32 = 2;

            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetFileInformationByHandle(
                    handle: *mut c_void,
                    class: i32,
                    info: *const c_void,
                    size: u32,
                ) -> i32;
            }

            // Windows unlinks the name on closing the deletion handle. Keep the
            // original handle locked until the caller finishes directory removal.
            let deletion_handle = File::options()
                .access_mode(DELETE | FILE_READ_ATTRIBUTES)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&self.path)?;
            if !metadata::regular(&deletion_handle.metadata()?)
                || Identity::opened(&deletion_handle)? != Identity::opened(&self.file)?
            {
                return Err(unreadable());
            }
            let flags = FILE_DISPOSITION_DELETE | FILE_DISPOSITION_POSIX_SEMANTICS;
            if unsafe {
                SetFileInformationByHandle(
                    deletion_handle.as_raw_handle(),
                    FILE_DISPOSITION_INFO_EX,
                    std::ptr::from_ref(&flags).cast(),
                    size_of::<u32>() as u32,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            drop(deletion_handle);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            fs::remove_file(&self.path)
        }
    }

    pub(super) fn validate(&self) -> io::Result<()> {
        if Identity::opened(&self.file)? != Identity::named(&self.path)?
            || Identity::named(self.path.parent().ok_or_else(unreadable)?)? != self.directory
        {
            return Err(unreadable());
        }
        Ok(())
    }
}
