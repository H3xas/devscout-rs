use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub(super) fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn components(path: &Path) -> VecDeque<PathBuf> {
    path.components().map(|c| c.as_os_str().into()).collect()
}

pub(super) fn resolve(path: &Path, candidates: &mut Vec<PathBuf>) -> io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut pending = components(&absolute);
    let mut current = PathBuf::new();
    let mut links = 0;
    while let Some(part) = pending.pop_front() {
        match part.components().next() {
            Some(Component::ParentDir) => {
                current.pop();
            }
            Some(Component::CurDir) => {}
            // A verbatim drive without its root names the volume device, which
            // has no metadata to read. The root component follows it.
            Some(Component::Prefix(_)) => {
                current.push(&part);
                continue;
            }
            _ => current.push(&part),
        }
        let target = match fs::symlink_metadata(&current) {
            Ok(meta) => link_target(&current, &meta)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        if let Some(target) = target {
            candidates.push(current.clone());
            links += 1;
            if links > 40 {
                return Err(io::Error::other("symlink cycle"));
            }
            // A dangling link is ambiguous, even when its target could be created.
            fs::metadata(&current)?;
            current.pop();
            let mut target_parts = components(&target);
            target_parts.append(&mut pending);
            pending = target_parts;
        }
    }
    candidates.push(current.clone());
    Ok(current)
}

fn link_target(path: &Path, meta: &fs::Metadata) -> io::Result<Option<PathBuf>> {
    if meta.file_type().is_symlink() {
        return fs::read_link(path).map(Some);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and other reparse aliases must not hide a target worktree.
        if meta.file_attributes() & 0x400 != 0 {
            return fs::canonicalize(path).map(Some);
        }
    }
    Ok(None)
}

pub(super) fn candidates(store: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let resolved = resolve(store, &mut paths)?;
    for base in [store, resolved.as_path()] {
        for suffix in ["-wal", "-shm"] {
            resolve(&sidecar(base, suffix), &mut paths)?;
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub(super) fn owner(path: &Path) -> io::Result<Option<PathBuf>> {
    for ancestor in path.parent().into_iter().flat_map(Path::ancestors) {
        match fs::symlink_metadata(ancestor.join(".git")) {
            Ok(_) => return Ok(Some(ancestor.to_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}
