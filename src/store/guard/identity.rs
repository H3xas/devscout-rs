use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

pub(super) struct Identity {
    path: PathBuf,
    canonical: Option<PathBuf>,
    #[cfg(unix)]
    inode: Option<(u64, u64)>,
}

impl Identity {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            canonical: std::fs::canonicalize(&path).ok(),
            #[cfg(unix)]
            inode: std::fs::metadata(&path).ok().map(|meta| {
                use std::os::unix::fs::MetadataExt;
                (meta.dev(), meta.ino())
            }),
            path,
        }
    }

    pub(super) fn matches(&self, indexed: &Self, symlink: bool) -> Result<bool, ()> {
        self.matches_with(indexed, symlink, names_equal)
    }

    fn matches_with(
        &self,
        indexed: &Self,
        symlink: bool,
        names_equal: impl Fn(&Path, &OsStr, &OsStr) -> Result<bool, ()>,
    ) -> Result<bool, ()> {
        let path = &self.path;
        if path == &indexed.path || (symlink && path.starts_with(&indexed.path)) {
            return Ok(true);
        }
        #[cfg(unix)]
        if self.inode.is_some() && self.inode == indexed.inode {
            return Ok(true);
        }
        if let (Some(path), Some(indexed)) = (&self.canonical, &indexed.canonical) {
            if path == indexed || (symlink && path.starts_with(indexed)) {
                return Ok(true);
            }
        }
        // A later unrelated component can rule out an alias even when an earlier
        // component differs only by case. Establish that before asking the volume.
        if !may_alias(path, &indexed.path, symlink)? {
            return Ok(false);
        }
        let mut left = path.components();
        let mut parent = PathBuf::new();
        for right in indexed.path.components() {
            let Some(component) = left.next() else {
                return Ok(false);
            };
            if component != right {
                let (Component::Normal(a), Component::Normal(b)) = (component, right) else {
                    return Ok(false);
                };
                if !names_equal(&parent, a, b)? {
                    return Ok(false);
                }
            }
            parent.push(component.as_os_str());
        }
        Ok(symlink || left.next().is_none())
    }
}

fn may_alias(path: &Path, indexed: &Path, symlink: bool) -> Result<bool, ()> {
    let mut left = path.components();
    for right in indexed.components() {
        let Some(component) = left.next() else {
            return Ok(false);
        };
        if component != right {
            let (Component::Normal(a), Component::Normal(b)) = (component, right) else {
                return Ok(false);
            };
            if !names_may_alias(a, b)? {
                return Ok(false);
            }
        }
    }
    Ok(symlink || left.next().is_none())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn names_may_alias(a: &OsStr, b: &OsStr) -> Result<bool, ()> {
    Ok(portable_names_may_alias(a, b))
}

#[cfg(any(not(any(target_os = "macos", windows)), test))]
fn portable_names_may_alias(a: &OsStr, b: &OsStr) -> bool {
    let (a, b) = (a.as_encoded_bytes(), b.as_encoded_bytes());
    // Non-ASCII folding depends on the filesystem's Unicode table. Keep such
    // pairs for the live comparison rather than guessing a portable table.
    !a.is_ascii() || !b.is_ascii() || a.eq_ignore_ascii_case(b)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn names_equal(_parent: &Path, _a: &OsStr, _b: &OsStr) -> Result<bool, ()> {
    Ok(false)
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn existing_parent(parent: &Path) -> Result<&Path, ()> {
    for path in parent.ancestors() {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_dir() => return Ok(path),
            Ok(_) => return Err(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(()),
        }
    }
    Err(())
}

#[cfg(target_os = "linux")]
fn names_equal(parent: &Path, _a: &OsStr, _b: &OsStr) -> Result<bool, ()> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn ioctl(fd: std::ffi::c_int, request: std::ffi::c_ulong, ...) -> std::ffi::c_int;
    }
    let directory = std::fs::File::open(existing_parent(parent)?).map_err(|_| ())?;
    let mut flags: std::ffi::c_long = 0;
    let request =
        0x8000_6601 | ((std::mem::size_of::<std::ffi::c_long>() as std::ffi::c_ulong) << 16);
    let result = unsafe {
        ioctl(
            directory.as_raw_fd(),
            request,
            std::ptr::from_mut(&mut flags),
        )
    };
    // Casefold directories need a filesystem-specific Unicode table. Refuse
    // unprovable missing aliases instead of assuming byte-sensitive names.
    if result != 0 || flags & 0x4000_0000 != 0 {
        return Err(());
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
fn names_equal(parent: &Path, a: &OsStr, b: &OsStr) -> Result<bool, ()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn pathconf(path: *const std::ffi::c_char, name: std::ffi::c_int) -> std::ffi::c_long;
    }
    let parent = CString::new(existing_parent(parent)?.as_os_str().as_bytes()).map_err(|_| ())?;
    // The SDK defines _PC_CASE_SENSITIVE as 11; the live volume decides,
    // rather than a repository-controlled core.ignorecase setting.
    let sensitive = unsafe { pathconf(parent.as_ptr(), 11) };
    if sensitive < 0 {
        return Err(());
    }
    compare_names(a, b, sensitive == 0)
}

#[cfg(target_os = "macos")]
fn names_may_alias(a: &OsStr, b: &OsStr) -> Result<bool, ()> {
    compare_names(a, b, true)
}

#[cfg(target_os = "macos")]
fn compare_names(a: &OsStr, b: &OsStr, ignore_case: bool) -> Result<bool, ()> {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            len: isize,
            encoding: u32,
            external: u8,
        ) -> *const c_void;
        fn CFStringCompare(a: *const c_void, b: *const c_void, flags: usize) -> isize;
        fn CFRelease(value: *const c_void);
    }
    let create = |name: &OsStr| {
        let bytes = name.as_bytes();
        unsafe {
            CFStringCreateWithBytes(
                std::ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                0x0800_0100,
                0,
            )
        }
    };
    let left = create(a);
    let right = create(b);
    let result = if left.is_null() || right.is_null() {
        Err(())
    } else {
        // Nonliteral comparison preserves the filesystem's canonical Unicode
        // aliases even when neither indexed leaf currently exists on disk.
        Ok(unsafe { CFStringCompare(left, right, 16 | usize::from(ignore_case)) } == 0)
    };
    for value in [left, right] {
        if !value.is_null() {
            unsafe {
                CFRelease(value);
            }
        }
    }
    result
}

#[cfg(windows)]
fn names_equal(parent: &Path, a: &OsStr, b: &OsStr) -> Result<bool, ()> {
    use std::ffi::c_void;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            data: *mut c_void,
            size: u32,
        ) -> i32;
    }
    let directory = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(0x0200_0000)
        .open(existing_parent(parent)?)
        .map_err(|_| ())?;
    let mut flags: u32 = 0;
    let read = unsafe {
        GetFileInformationByHandleEx(
            directory.as_raw_handle(),
            23,
            std::ptr::from_mut(&mut flags).cast(),
            4,
        )
    };
    if read == 0 {
        return Err(());
    }
    compare_names(a, b, flags & 1 == 0)
}

#[cfg(windows)]
fn names_may_alias(a: &OsStr, b: &OsStr) -> Result<bool, ()> {
    compare_names(a, b, true)
}

#[cfg(windows)]
fn compare_names(a: &OsStr, b: &OsStr, ignore_case: bool) -> Result<bool, ()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CompareStringOrdinal(
            a: *const u16,
            len_a: i32,
            b: *const u16,
            len_b: i32,
            ignore_case: i32,
        ) -> i32;
    }
    let left: Vec<_> = a.encode_wide().collect();
    let right: Vec<_> = b.encode_wide().collect();
    let result = unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len().try_into().map_err(|_| ())?,
            right.as_ptr(),
            right.len().try_into().map_err(|_| ())?,
            i32::from(ignore_case),
        )
    };
    if result == 0 {
        return Err(());
    }
    Ok(result == 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracked_sqlite_store_ac_5_unrelated_entries_skip_failed_case_query() {
        let path = Path::new("/repo/.scout/cache.db");
        for (entry, symlink) in [
            ("/repo/README.md", false),
            ("/repo/src/file.rs", false),
            ("/repo/.scout/other.db", false),
            ("/repo/.SCOUT/other.db", false),
            ("/repo/.scout/cache.db/child", false),
            ("/repo/source", true),
        ] {
            assert_eq!(
                Identity::new(path.into()).matches_with(
                    &Identity::new(entry.into()),
                    symlink,
                    |_, _, _| Err(())
                ),
                Ok(false),
                "{entry}"
            );
        }
    }

    #[test]
    fn tracked_sqlite_store_ac_4_exact_and_symlink_ancestor_skip_case_query() {
        let path = Identity::new("/repo/.scout/cache.db".into());
        for (entry, symlink) in [("/repo/.scout/cache.db", false), ("/repo/.scout", true)] {
            assert_eq!(
                path.matches_with(&Identity::new(entry.into()), symlink, |_, _, _| Err(())),
                Ok(true)
            );
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn tracked_sqlite_store_ac_4_unicode_alias_keeps_failed_case_query() {
        assert_eq!(
            Identity::new("/repo/cafÉ.db".into()).matches_with(
                &Identity::new("/repo/CAFÉ.DB".into()),
                false,
                |_, _, _| Err(())
            ),
            Err(())
        );
    }

    #[test]
    fn tracked_sqlite_store_ac_4_portable_filter_keeps_unknown_unicode() {
        for (a, b, possible) in [
            ("cache.db", "README.md", false),
            ("cache.db", "CACHE.DB", true),
            ("café.db", "cafe\u{301}.db", true),
            ("K.db", "K.db", true),
            ("ss.db", "ß.db", true),
        ] {
            assert_eq!(
                portable_names_may_alias(OsStr::new(a), OsStr::new(b)),
                possible
            );
        }
    }

    #[test]
    fn tracked_sqlite_store_ac_5_possible_alias_keeps_failed_case_query() {
        assert_eq!(
            Identity::new("/repo/.scout/cache.db".into()).matches_with(
                &Identity::new("/repo/.SCOUT/CACHE.DB".into()),
                false,
                |_, _, _| Err(())
            ),
            Err(())
        );
    }
}
