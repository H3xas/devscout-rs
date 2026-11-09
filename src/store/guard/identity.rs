use std::ffi::OsStr;
use std::path::{Component, Path};

pub(super) fn matches(path: &Path, indexed: &Path, symlink: bool) -> Result<bool, ()> {
    if path == indexed || (symlink && path.starts_with(indexed)) {
        return Ok(true);
    }
    #[cfg(unix)]
    if let (Ok(a), Ok(b)) = (std::fs::metadata(path), std::fs::metadata(indexed)) {
        use std::os::unix::fs::MetadataExt;
        if a.dev() == b.dev() && a.ino() == b.ino() {
            return Ok(true);
        }
    }
    if let (Ok(path), Ok(indexed)) = (std::fs::canonicalize(path), std::fs::canonicalize(indexed)) {
        if path == indexed || (symlink && path.starts_with(indexed)) {
            return Ok(true);
        }
    }
    let mut left = path.components();
    let mut parent = std::path::PathBuf::new();
    for right in indexed.components() {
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
    use std::ffi::{c_void, CString};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn pathconf(path: *const std::ffi::c_char, name: std::ffi::c_int) -> std::ffi::c_long;
    }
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
    let parent = CString::new(existing_parent(parent)?.as_os_str().as_bytes()).map_err(|_| ())?;
    // The SDK defines _PC_CASE_SENSITIVE as 11; the live volume decides,
    // rather than a repository-controlled core.ignorecase setting.
    let sensitive = unsafe { pathconf(parent.as_ptr(), 11) };
    if sensitive < 0 {
        return Err(());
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
        Ok(unsafe { CFStringCompare(left, right, 16 | usize::from(sensitive == 0)) } == 0)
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
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            data: *mut c_void,
            size: u32,
        ) -> i32;
        fn CompareStringOrdinal(
            a: *const u16,
            len_a: i32,
            b: *const u16,
            len_b: i32,
            ignore_case: i32,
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
    let left: Vec<_> = a.encode_wide().collect();
    let right: Vec<_> = b.encode_wide().collect();
    let result = unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len().try_into().map_err(|_| ())?,
            right.as_ptr(),
            right.len().try_into().map_err(|_| ())?,
            i32::from(flags & 1 == 0),
        )
    };
    if result == 0 {
        return Err(());
    }
    Ok(result == 2)
}
