//! Cache names shared by readers and exclusive cleanup.

const KEY_LEN: usize = 16;

pub(super) fn kept_name(worktree: &str, identity: &str) -> String {
    format!("{worktree}.{identity}.pair")
}

/// `<worktree>.readers`, the file a read of that worktree locks.
pub(super) fn readers_name(worktree: &str) -> String {
    format!("{worktree}.readers")
}

/// The worktree key a status directory name belongs to, or `None` for a name
/// that [`classify`] accepts for no key and that is no reader lock.
pub(super) fn key_of(name: &str) -> Option<&str> {
    let offsets = if name.starts_with('.') {
        [1, 0]
    } else {
        [0, 1]
    };
    offsets.into_iter().find_map(|skip| {
        let key = name.get(skip..)?.get(..KEY_LEN)?;
        let accepted = classify(name, key).is_some() || name == readers_name(key);
        accepted.then_some(key)
    })
}

/// The names a cleanup may remove, for one worktree key.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Entry<'a> {
    /// `<worktree>.<identity>.pair`
    Pair(&'a str),
    /// `<worktree>.snapshot.<pid>.<n>`
    Snapshot,
    Publish,
    /// `<worktree>.snapshot.<pid>.<n>.lock`, Git's lock on a snapshot.
    SnapshotLock,
    /// The `.kept` and `.index` copy names of earlier builds.
    EarlierCopy,
    /// `<worktree>.<identity>.index.lock`, an earlier build's Git lock.
    EarlierLock,
    /// `.<worktree>.<identity>.index.tmp.<pid>.<n>`, an earlier build's
    /// temporary file.
    EarlierTemp,
}

pub(super) fn classify<'a>(name: &'a str, worktree: &str) -> Option<Entry<'a>> {
    if let Some(rest) = name.strip_prefix('.') {
        return earlier_temp(rest, worktree);
    }
    let rest = name.strip_prefix(worktree)?.strip_prefix('.')?;
    if let Some(tail) = rest.strip_prefix("publish.") {
        let (pid, counter) = tail.split_once('.')?;
        return (digits(pid) && digits(counter)).then_some(Entry::Publish);
    }
    if let Some(entry) = snapshot(rest) {
        return entry.into();
    }
    let (identity, tail) = rest.split_at_checked(KEY_LEN)?;
    if !is_key(identity) {
        return None;
    }
    match tail {
        ".pair" => Some(Entry::Pair(identity)),
        ".kept" => Some(Entry::EarlierCopy),
        ".index" => Some(Entry::EarlierCopy),
        ".index.lock" => Some(Entry::EarlierLock),
        _ => None,
    }
}

/// A snapshot name, or its Git lock, from the part after `<worktree>.`.
fn snapshot(rest: &str) -> Option<Entry<'_>> {
    let tail = rest.strip_prefix("snapshot.")?;
    let (body, locked) = match tail.strip_suffix(".lock") {
        Some(body) => (body, true),
        None => (tail, false),
    };
    let (pid, counter) = body.split_once('.')?;
    if !digits(pid) || !digits(counter) {
        return None;
    }
    Some(if locked {
        Entry::SnapshotLock
    } else {
        Entry::Snapshot
    })
}

/// An earlier build's temporary file, from the part after the leading dot.
fn earlier_temp<'a>(rest: &'a str, worktree: &str) -> Option<Entry<'a>> {
    let rest = rest.strip_prefix(worktree)?.strip_prefix('.')?;
    let (identity, tail) = rest.split_at_checked(KEY_LEN)?;
    let numbers = tail.strip_prefix(".index.tmp.")?;
    let (pid, counter) = numbers.split_once('.')?;
    (is_key(identity) && digits(pid) && digits(counter)).then_some(Entry::EarlierTemp)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_key(text: &str) -> bool {
    text.len() == KEY_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
