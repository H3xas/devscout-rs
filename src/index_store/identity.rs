use std::fs::{self, File};
use std::io;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Identity(u64, u64);

impl Identity {
    pub(super) fn named(path: &Path) -> io::Result<Self> {
        let meta = fs::symlink_metadata(path)?;
        if super::metadata::indirect(&meta) {
            return Err(super::unreadable());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Ok(Self(meta.dev(), meta.ino()))
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(0x0200_0000)
                .open(path)?;
            Self::opened(&file)
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(super::unreadable())
        }
    }

    pub(super) fn opened(file: &File) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = file.metadata()?;
            Ok(Self(meta.dev(), meta.ino()))
        }
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            use std::os::windows::io::AsRawHandle;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetFileInformationByHandle(handle: *mut c_void, info: *mut u32) -> i32;
            }
            let mut info = [0u32; 13];
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(
                u64::from(info[7]),
                (u64::from(info[11]) << 32) | u64::from(info[12]),
            ))
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(super::unreadable())
        }
    }
}
