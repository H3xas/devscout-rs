use std::path::{Path, PathBuf};

pub(super) fn filesystem_path(path: &Path) -> Result<Option<PathBuf>, ()> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.is_empty() || bytes == b":memory:" {
        return Ok(None);
    }
    let Some(uri) = bytes.strip_prefix(b"file:") else {
        return Ok(Some(path.to_owned()));
    };
    let uri = uri.split(|b| *b == b'#').next().ok_or(())?;
    let mut parts = uri.splitn(2, |b| *b == b'?');
    let mut name = parts.next().ok_or(())?;
    if let Some(authority) = name.strip_prefix(b"//") {
        let end = authority
            .iter()
            .position(|b| *b == b'/')
            .unwrap_or(authority.len());
        if !authority[..end].is_empty() && &authority[..end] != b"localhost" {
            return Err(());
        }
        name = &authority[end..];
    }
    let name = decode(name);
    let mut vfs = Vec::new();
    for parameter in parts.next().unwrap_or_default().split(|b| *b == b'&') {
        let mut pair = parameter.splitn(2, |b| *b == b'=');
        let key = decode(pair.next().unwrap_or_default());
        let value = decode(pair.next().unwrap_or_default());
        // After memory mode SQLite cannot raise access back to a disk mode.
        if key == b"mode" && value == b"memory" {
            return Ok(None);
        }
        if key == b"vfs" {
            vfs = value;
        }
    }
    if name.is_empty() || name == b":memory:" || vfs == b"memdb" {
        return Ok(None);
    }
    #[cfg(windows)]
    let name = windows_filename(name);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(Some(std::ffi::OsString::from_vec(name).into()))
    }
    #[cfg(not(unix))]
    {
        Ok(Some(std::str::from_utf8(&name).map_err(|_| ())?.into()))
    }
}

#[cfg(any(windows, test))]
fn windows_filename(mut name: Vec<u8>) -> Vec<u8> {
    if name.len() >= 4 && name[0] == b'/' && name[1].is_ascii_alphabetic() && &name[2..4] == b":/" {
        name.remove(0);
    }
    name
}

fn decode(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                let byte = a * 16 + b;
                // SQLite truncates this URI component at an escaped zero.
                if byte == 0 {
                    break;
                }
                output.push(byte);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    output
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracked_sqlite_store_ac_2_uri_paths_and_memory_modes() {
        for (uri, expected) in [
            ("file:content.db?mode=rw#ignored", "content.db"),
            ("file:///tmp/a%20b%3f.db", "/tmp/a b?.db"),
            ("file://localhost/tmp/db", "/tmp/db"),
            ("file:db%00ignored?mode=rw", "db"),
            ("file:db%zz", "db%zz"),
        ] {
            assert_eq!(
                filesystem_path(Path::new(uri)).unwrap(),
                Some(expected.into())
            );
        }
        for memory in [
            "",
            ":memory:",
            "file::memory:?cache=shared",
            "file:db?mo%64e=memory",
            "file:db?vfs=memdb",
            "file:db?mode=memory&mode=rw",
            "file:?mode=rwc",
        ] {
            assert!(
                filesystem_path(Path::new(memory)).unwrap().is_none(),
                "{memory}"
            );
        }
        assert!(filesystem_path(Path::new("file://remote/db")).is_err());
        assert_eq!(
            filesystem_path(Path::new("file:db?vfs=memdb&vfs=unix")).unwrap(),
            Some("db".into())
        );
    }

    #[test]
    fn tracked_sqlite_store_ac_2_windows_uri_drive() {
        assert_eq!(
            windows_filename(b"/C:/dir/content.db".to_vec()),
            b"C:/dir/content.db"
        );
        assert_eq!(windows_filename(b"/c:/a%20b.db".to_vec()), b"c:/a%20b.db");
        assert_eq!(
            windows_filename(b"/directory/content.db".to_vec()),
            b"/directory/content.db"
        );
        assert_eq!(
            windows_filename(b"//host/share/db".to_vec()),
            b"//host/share/db"
        );
    }
}
