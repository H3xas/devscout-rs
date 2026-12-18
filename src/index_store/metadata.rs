use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::unreadable;

const MAX_METADATA: u64 = 64 * 1024;

pub(super) fn regular(meta: &Metadata) -> bool {
    !indirect(meta) && meta.is_file()
}

pub(super) fn indirect(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub(super) fn optional_directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !indirect(&meta) && meta.is_dir() => Ok(true),
        Ok(_) => Err(unreadable()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(unreadable()),
    }
}

fn directory(path: &Path) -> io::Result<PathBuf> {
    let path = fs::canonicalize(path).map_err(|_| unreadable())?;
    if !optional_directory(&path)? {
        return Err(unreadable());
    }
    fs::read_dir(&path).map_err(|_| unreadable())?;
    Ok(path)
}

pub(super) fn declaration(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path).map_err(|_| unreadable())?;
    if !regular(&meta) {
        return Err(unreadable());
    }
    read_declaration(File::open(path).map_err(|_| unreadable())?)
}

pub(super) fn read_declaration(reader: impl Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_METADATA + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(unreadable());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| unreadable())?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    if text.trim().is_empty() || text.contains(['\0', '\n', '\r']) {
        return Err(unreadable());
    }
    Ok(text.to_owned())
}

pub(super) fn admin(root: &Path) -> io::Result<Option<PathBuf>> {
    let pointer = root.join(".git");
    match fs::symlink_metadata(&pointer) {
        Ok(meta) if !indirect(&meta) && meta.is_dir() => directory(&pointer).map(Some),
        Ok(meta) if meta.file_type().is_symlink() => directory(&pointer).map(Some),
        Ok(meta) if regular(&meta) => {
            let text = declaration(&pointer)?;
            let target = text
                .strip_prefix("gitdir: ")
                .filter(|s| !s.is_empty())
                .ok_or_else(unreadable)?;
            directory(&root.join(target)).map(Some)
        }
        Ok(_) => Err(unreadable()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::read_dir(root).map_err(|_| unreadable())?;
            Ok(None)
        }
        Err(_) => Err(unreadable()),
    }
}

pub(super) fn common(admin: &Path) -> io::Result<PathBuf> {
    match fs::symlink_metadata(admin.join("commondir")) {
        Ok(_) => directory(&admin.join(declaration(&admin.join("commondir"))?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => directory(admin),
        Err(_) => Err(unreadable()),
    }
}

pub(super) fn association(root: &Path, admin: &Path, common: &Path) -> io::Result<()> {
    if admin == common
        && fs::symlink_metadata(root.join(".git"))
            .map_err(|_| unreadable())?
            .is_file()
        && !optional_directory(&admin.join("objects"))?
    {
        return Err(unreadable());
    }
    if admin != common {
        let target = admin.join(declaration(&admin.join("gitdir"))?);
        if fs::canonicalize(target).map_err(|_| unreadable())? != root.join(".git") {
            return Err(unreadable());
        }
    }
    Ok(())
}
