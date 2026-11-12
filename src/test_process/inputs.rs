use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Inputs {
    pub root: PathBuf,
    pub keep_failed: bool,
}

pub fn inputs_from(vars: &[(OsString, OsString)]) -> Result<Inputs, String> {
    let get = |name: &str| {
        vars.iter()
            .rev()
            .find(|(k, _)| {
                #[cfg(windows)]
                {
                    k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(name))
                }
                #[cfg(not(windows))]
                {
                    k == name
                }
            })
            .map(|(_, v)| v)
    };
    let invalid = |detail: String| format!("test-temp-input-invalid: {detail}");
    let keep_failed = match get("DEVSCOUT_TEST_KEEP_FAILED").map(OsString::as_os_str) {
        None => false,
        Some(v) if v == OsStr::new("0") => false,
        Some(v) if v == OsStr::new("1") => true,
        _ => return Err(invalid("invalid retention value".into())),
    };
    let root = get("DEVSCOUT_TEST_TMP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    if !root.is_absolute() || !root.is_dir() {
        return Err(invalid(format!(
            "not an existing absolute directory: {}",
            root.display()
        )));
    }
    let metadata =
        std::fs::metadata(&root).map_err(|e| invalid(format!("{}: {e}", root.display())))?;
    #[cfg(unix)]
    if metadata.permissions().readonly() {
        return Err(invalid(format!(
            "directory is read-only: {}",
            root.display()
        )));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(root.as_os_str().as_bytes())
            .map_err(|e| invalid(e.to_string()))?;
        if unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::W_OK | libc::X_OK) } != 0 {
            return Err(invalid(format!(
                "{}: {}",
                root.display(),
                std::io::Error::last_os_error()
            )));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .access_mode(0x0001 | 0x0002 | 0x0004)
            .custom_flags(0x0200_0000)
            .open(&root)
            .map_err(|e| invalid(format!("{}: {e}", root.display())))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o222 == 0 || metadata.permissions().mode() & 0o111 == 0
        {
            return Err(invalid(format!(
                "directory is unusable: {}",
                root.display()
            )));
        }
    }
    std::fs::read_dir(&root).map_err(|e| invalid(format!("{}: {e}", root.display())))?;
    Ok(Inputs { root, keep_failed })
}
