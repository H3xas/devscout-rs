//! Content identity for complete source trees, shared by the build and its tests.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The digest and the complete Cargo change-detection input set.
pub struct Identity {
    /// Lowercase SHA-256 over framed relative names and raw file bytes.
    pub digest: String,
    /// Files and directories whose bytes or membership affect the digest.
    pub watched: Vec<PathBuf>,
}

fn input_error(path: &Path, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{}: {error}", path.display()))
}

fn collect(path: &Path, files: &mut Vec<PathBuf>, watched: &mut Vec<PathBuf>) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|error| input_error(path, error))?;
    watched.push(path.to_path_buf());
    if metadata.is_file() {
        files.push(path.to_path_buf());
    } else if metadata.is_dir() {
        for entry in fs::read_dir(path).map_err(|error| input_error(path, error))? {
            let entry = entry.map_err(|error| input_error(path, error))?;
            collect(&entry.path(), files, watched)?;
        }
    } else {
        return Err(input_error(
            path,
            "identity input must be a regular file or directory",
        ));
    }
    Ok(())
}

fn relative_name(root: &Path, path: &Path) -> io::Result<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|error| input_error(path, error))?;
    let mut names = Vec::new();
    for part in relative.components() {
        let name = part
            .as_os_str()
            .to_str()
            .filter(|name| !name.contains(['\\', '\n', '\r']))
            .ok_or_else(|| input_error(path, "identity input has an unsafe or non-UTF-8 name"))?;
        names.push(name);
    }
    Ok(names.join("/"))
}

/// Hashes every regular file under `src/` and the required `Cargo.lock`.
///
/// Symlinks and special files are refused so no required input can disappear
/// behind a skipped traversal or point outside the packaged source tree.
pub fn compute(root: &Path) -> io::Result<Identity> {
    let src = root.join("src");
    if !fs::symlink_metadata(&src)
        .map_err(|error| input_error(&src, error))?
        .is_dir()
    {
        return Err(input_error(
            &src,
            "required source directory is not a directory",
        ));
    }
    let lock = root.join("Cargo.lock");
    if !fs::symlink_metadata(&lock)
        .map_err(|error| input_error(&lock, error))?
        .is_file()
    {
        return Err(input_error(
            &lock,
            "required lockfile is not a regular file",
        ));
    }
    let mut files = Vec::new();
    let mut watched = Vec::new();
    collect(&src, &mut files, &mut watched)?;
    collect(&lock, &mut files, &mut watched)?;
    let mut named = files
        .into_iter()
        .map(|path| Ok((relative_name(root, &path)?, path)))
        .collect::<io::Result<Vec<_>>>()?;
    named.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut hash = Sha256::new();
    hash.update(b"devscout-fragment-build-identity\0v1\0");
    for (name, path) in named {
        let bytes = fs::read(&path).map_err(|error| input_error(&path, error))?;
        hash.update((name.len() as u64).to_be_bytes());
        hash.update(name.as_bytes());
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(&bytes);
    }
    for path in &watched {
        relative_name(root, path)?;
    }
    watched.sort();
    let digest = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Identity { digest, watched })
}
