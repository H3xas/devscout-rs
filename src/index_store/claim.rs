use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use super::{identity::Identity, metadata, unreadable, IndexStore};

pub(crate) struct Claim {
    file: File,
    path: PathBuf,
    directory: Identity,
}

impl Claim {
    pub(crate) fn acquire(store: &IndexStore) -> io::Result<Self> {
        store.create()?;
        let claim = Self::open(&store.directory, false)?;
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
            use std::os::windows::io::AsRawHandle;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetFileInformationByHandle(
                    handle: *mut c_void,
                    class: i32,
                    info: *const c_void,
                    size: u32,
                ) -> i32;
            }
            // POSIX disposition removes the name while this handle keeps the claim.
            let flags = 3u32;
            if unsafe {
                SetFileInformationByHandle(
                    self.file.as_raw_handle(),
                    21,
                    std::ptr::from_ref(&flags).cast(),
                    4,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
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
