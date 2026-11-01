//! The crate's one exclusive atomic writer.
//!
//! A write goes to a temporary file in the target's own directory and then a
//! rename, so a reader sees either the old file or the complete new one and
//! never a partial write. Every new file is created with `create_new`: a name
//! that is already taken is skipped whatever entry holds it, so a planted
//! symlink is never followed and an unrelated file is never truncated.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// How many candidate names one run may try before it gives up. Every attempt
/// is an exclusive create, so a taken name costs an attempt and never a write.
const ATTEMPTS: u64 = 64;

/// One counter for every temporary name in the process. Two writers in one
/// process therefore never build the same name, whatever target they write.
static NAME_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Creates the first free candidate name, writes `bytes` through the returned
/// handle and returns the created path.
///
/// A name whose exclusive create fails with `AlreadyExists` is skipped, and
/// any other create error stops the write. A failed write or flush removes the
/// file this run created. When every candidate is taken the result is
/// `AlreadyExists` with the export writer's refusal text.
pub(crate) fn create_exclusive(
    names: impl Iterator<Item = PathBuf>,
    bytes: &[u8],
) -> io::Result<PathBuf> {
    create_exclusive_with(names, |file| file.write_all(bytes))
}

/// [`create_exclusive`] for content that is not in memory: `fill` writes the
/// new file through its handle, once, and may set its metadata too.
///
/// A failed `fill` or flush removes the file this run created.
pub(crate) fn create_exclusive_with(
    names: impl Iterator<Item = PathBuf>,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    for name in names {
        #[cfg(test)]
        test_support::record_try(&name);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&name)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        if let Err(error) = fill(&mut file).and_then(|()| file.flush()) {
            drop(file);
            let _ = fs::remove_file(&name);
            return Err(error);
        }
        return Ok(name);
    }
    Err(every_name_taken())
}

fn every_name_taken() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "every temporary name beside the output is taken",
    )
}

/// Writes `bytes` to `target` through a temporary file and a rename.
///
/// The temporary file is removed on any failure, the rename included, and only
/// when this run created it: an entry that was already at the name belongs to
/// whoever put it there.
pub(crate) fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    replace_via(target, bytes, tmp_names(target))
}

fn replace_via(
    target: &Path,
    bytes: &[u8],
    names: impl Iterator<Item = PathBuf>,
) -> io::Result<()> {
    let created = create_exclusive(names, bytes)?;
    if let Err(error) = fs::rename(&created, target) {
        let _ = fs::remove_file(&created);
        return Err(error);
    }
    Ok(())
}

/// Publishes the file at `created` under `target` only when no entry holds
/// `target`, and removes `created` in every case.
///
/// The hard link never replaces or follows an entry at `target`, so of several
/// writers racing for one name exactly one publishes. `Ok(false)` means an
/// entry was already there; the caller decides whether it may use it.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn publish_if_absent(created: &Path, target: &Path) -> io::Result<bool> {
    let linked = fs::hard_link(created, target);
    let _ = fs::remove_file(created);
    match linked {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

/// The candidate temporary names for `target`: `.{name}.tmp.{pid}.{counter}`,
/// in the target's own directory so the final rename stays same-filesystem.
pub(crate) fn tmp_names(target: &Path) -> impl Iterator<Item = PathBuf> {
    #[cfg(test)]
    if let Some(names) = test_support::take_candidates() {
        return Names(NamesInner::Fixed(names.into_iter()));
    }
    let dir = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    Names(NamesInner::Temp {
        dir,
        name: file_name(target, "artifact"),
        pid: std::process::id(),
        remaining: ATTEMPTS,
    })
}

/// The candidate backup names for `target`: `{name}.bak.{stamp}`, beside the
/// target. `stamp` is called once for each candidate, and again when the clock
/// gives the previous stamp, so one run never offers the same name twice.
pub(crate) fn backup_names(
    target: &Path,
    stamp: impl FnMut() -> String + 'static,
) -> impl Iterator<Item = PathBuf> {
    #[cfg(test)]
    if let Some(names) = test_support::take_candidates() {
        return Names(NamesInner::Fixed(names.into_iter()));
    }
    Names(NamesInner::Backup {
        target: target.to_path_buf(),
        name: file_name(target, "backup"),
        stamp: Box::new(stamp),
        previous: None,
        remaining: ATTEMPTS,
    })
}

fn file_name(target: &Path, fallback: &str) -> String {
    target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(fallback)
        .to_string()
}

struct Names(NamesInner);

enum NamesInner {
    Temp {
        dir: PathBuf,
        name: String,
        pid: u32,
        remaining: u64,
    },
    Backup {
        target: PathBuf,
        name: String,
        stamp: Box<dyn FnMut() -> String>,
        previous: Option<String>,
        remaining: u64,
    },
    #[cfg(test)]
    Fixed(std::vec::IntoIter<PathBuf>),
}

impl Iterator for Names {
    type Item = PathBuf;

    fn next(&mut self) -> Option<PathBuf> {
        match &mut self.0 {
            NamesInner::Temp {
                dir,
                name,
                pid,
                remaining,
            } => {
                if *remaining == 0 {
                    return None;
                }
                *remaining -= 1;
                let counter = NAME_COUNTER.fetch_add(1, Ordering::Relaxed);
                Some(dir.join(format!(".{name}.tmp.{pid}.{counter}")))
            }
            NamesInner::Backup {
                target,
                name,
                stamp,
                previous,
                remaining,
            } => {
                if *remaining == 0 {
                    return None;
                }
                *remaining -= 1;
                let mut value = stamp();
                while previous.as_deref() == Some(value.as_str()) {
                    value = stamp();
                }
                *previous = Some(value.clone());
                Some(target.with_file_name(format!("{name}.bak.{value}")))
            }
            #[cfg(test)]
            NamesInner::Fixed(names) => names.next(),
        }
    }
}

/// The test seam: a thread-local candidate override, a log of tried names, and
/// entry helpers that let a writer test plant and compare planted entries.
///
/// The cargo test runner gives each test its own thread, and a writer runs on
/// the thread of its caller, so an override reaches exactly one test.
#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static CANDIDATES: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
        static TRIED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn take_candidates() -> Option<Vec<PathBuf>> {
        CANDIDATES.with(|slot| slot.borrow_mut().take())
    }

    pub(crate) fn record_try(name: &Path) {
        TRIED.with(|tried| tried.borrow_mut().push(name.to_path_buf()));
    }

    /// Runs `run` with `names` as this thread's candidate list and returns the
    /// value with every name the primitive tried, in order.
    ///
    /// A list still in its slot after the run shows that the writer never
    /// reached the primitive.
    pub(crate) fn with_candidates<T>(
        names: Vec<PathBuf>,
        run: impl FnOnce() -> T,
    ) -> (T, Vec<PathBuf>) {
        CANDIDATES.with(|slot| *slot.borrow_mut() = Some(names));
        TRIED.with(|tried| tried.borrow_mut().clear());
        let value = run();
        let left = CANDIDATES.with(|slot| slot.borrow_mut().take());
        let tried = TRIED.with(|tried| std::mem::take(&mut *tried.borrow_mut()));
        assert!(left.is_none(), "the writer did not reach the primitive");
        (value, tried)
    }

    /// Runs `run` with no override and returns the value with the tried names.
    pub(crate) fn tries<T>(run: impl FnOnce() -> T) -> (T, Vec<PathBuf>) {
        TRIED.with(|tried| tried.borrow_mut().clear());
        let value = run();
        let tried = TRIED.with(|tried| std::mem::take(&mut *tried.borrow_mut()));
        (value, tried)
    }

    pub(crate) fn plant_file(path: &Path, bytes: &[u8]) {
        std::fs::write(path, bytes).expect("plant a file");
    }

    #[cfg(unix)]
    pub(crate) fn plant_symlink(path: &Path, target: &Path) {
        std::os::unix::fs::symlink(target, path).expect("plant a symlink");
    }

    pub(crate) fn plant_dir(path: &Path, child: &str, bytes: &[u8]) {
        std::fs::create_dir_all(path).expect("plant a directory");
        std::fs::write(path.join(child), bytes).expect("plant a directory child");
    }

    #[cfg(unix)]
    pub(crate) fn plant_socket(path: &Path) -> std::os::unix::net::UnixListener {
        std::os::unix::net::UnixListener::bind(path).expect("plant a socket")
    }

    #[derive(Debug, PartialEq)]
    pub(crate) enum EntryKind {
        File,
        Symlink,
        Directory,
        Socket,
        Missing,
    }

    #[derive(Debug, PartialEq)]
    pub(crate) struct EntrySnapshot {
        pub kind: EntryKind,
        pub bytes: Option<Vec<u8>>,
        pub link: Option<PathBuf>,
        pub children: Vec<String>,
    }

    pub(crate) fn snapshot_entry(path: &Path) -> EntrySnapshot {
        let metadata = match std::fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(_) => {
                return EntrySnapshot {
                    kind: EntryKind::Missing,
                    bytes: None,
                    link: None,
                    children: Vec::new(),
                }
            }
        };
        let file_type = metadata.file_type();
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt as _;
            if file_type.is_socket() {
                return EntrySnapshot {
                    kind: EntryKind::Socket,
                    bytes: None,
                    link: None,
                    children: Vec::new(),
                };
            }
        }
        if file_type.is_symlink() {
            return EntrySnapshot {
                kind: EntryKind::Symlink,
                bytes: None,
                link: std::fs::read_link(path).ok(),
                children: Vec::new(),
            };
        }
        if file_type.is_dir() {
            let mut children: Vec<String> = std::fs::read_dir(path)
                .expect("read the planted directory")
                .map(|entry| {
                    entry
                        .expect("read a planted directory entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            children.sort();
            return EntrySnapshot {
                kind: EntryKind::Directory,
                bytes: None,
                link: None,
                children,
            };
        }
        EntrySnapshot {
            kind: EntryKind::File,
            bytes: std::fs::read(path).ok(),
            link: None,
            children: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
