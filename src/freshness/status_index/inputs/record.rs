//! Strict record encoding and filesystem identities, without Git subprocesses.

use std::fs::{self, Metadata};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use super::super::pair::{decimal, hex, unhex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stat {
    dev: u64,
    ino: u64,
    mode: u32,
    size: u64,
    mtime: i64,
    mtime_ns: i64,
    ctime: i64,
    ctime_ns: i64,
}

impl Stat {
    fn from(meta: &Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            mode: meta.mode(),
            size: meta.size(),
            mtime: meta.mtime(),
            mtime_ns: meta.mtime_nsec(),
            ctime: meta.ctime(),
            ctime_ns: meta.ctime_nsec(),
        }
    }

    fn text(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}.{}:{}.{}",
            self.dev,
            self.ino,
            self.mode,
            self.size,
            self.mtime,
            self.mtime_ns,
            self.ctime,
            self.ctime_ns
        )
    }

    fn parse(text: &str) -> Option<Self> {
        let fields: Vec<_> = text.split(':').collect();
        let [dev, ino, mode, size, mtime, ctime] = fields.as_slice() else {
            return None;
        };
        let (mtime, mtime_ns) = mtime.split_once('.')?;
        let (ctime, ctime_ns) = ctime.split_once('.')?;
        let out = Self {
            dev: decimal(dev)?,
            ino: decimal(ino)?,
            mode: decimal(mode)?,
            size: decimal(size)?,
            mtime: mtime.parse().ok()?,
            mtime_ns: decimal(mtime_ns)?,
            ctime: ctime.parse().ok()?,
            ctime_ns: decimal(ctime_ns)?,
        };
        (out.mtime_ns < 1_000_000_000 && out.ctime_ns < 1_000_000_000 && out.text() == text)
            .then_some(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Missing,
    File(Stat),
    Link(Stat, Option<Stat>),
}

fn absent(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.kind() == std::io::ErrorKind::NotADirectory
}

impl Entry {
    pub(super) fn read(path: &Path) -> Option<Self> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if absent(&e) => return Some(Self::Missing),
            Err(_) => return None,
        };
        if !meta.file_type().is_symlink() {
            return Some(Self::File(Stat::from(&meta)));
        }
        let target = match fs::metadata(path) {
            Ok(meta) => Some(Stat::from(&meta)),
            Err(e) if absent(&e) => None,
            Err(_) => return None,
        };
        Some(Self::Link(Stat::from(&meta), target))
    }

    fn text(&self) -> String {
        match self {
            Self::Missing => "missing".into(),
            Self::File(stat) => format!("file {}", stat.text()),
            Self::Link(stat, target) => format!(
                "link {} {}",
                stat.text(),
                target.as_ref().map_or_else(|| "missing".into(), Stat::text)
            ),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        if text == "missing" {
            return Some(Self::Missing);
        }
        if let Some(stat) = text.strip_prefix("file ") {
            return Some(Self::File(Stat::parse(stat)?));
        }
        let (stat, target) = text.strip_prefix("link ")?.split_once(' ')?;
        Some(Self::Link(
            Stat::parse(stat)?,
            if target == "missing" {
                None
            } else {
                Some(Stat::parse(target)?)
            },
        ))
    }

    pub(super) fn racy(&self, time: i64) -> bool {
        match self {
            Self::Missing => false,
            Self::File(stat) => stat.mtime >= time,
            Self::Link(stat, target) => {
                stat.mtime >= time || target.as_ref().is_some_and(|s| s.mtime >= time)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Record {
    pub(in super::super) time: (i64, i64),
    pub(super) env: Vec<(String, String)>,
    pub(super) git: (PathBuf, Entry),
    pub(super) files: Vec<(PathBuf, Entry)>,
    pub(super) trees: Vec<(PathBuf, Entry)>,
}

impl Record {
    pub(in super::super) fn encode(&self) -> Vec<u8> {
        let mut text = format!("time {} {}\n", self.time.0, self.time.1);
        for (name, value) in &self.env {
            text.push_str(&format!("env {name} {value}\n"));
        }
        text.push_str(&path_line("git", &self.git));
        for file in &self.files {
            text.push_str(&path_line("file", file));
        }
        for tree in &self.trees {
            text.push_str(&path_line("tree", tree));
        }
        text.into_bytes()
    }

    pub(in super::super) fn decode(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
        let mut lines = text.split('\n').peekable();
        let (sec, ns) = lines.next()?.strip_prefix("time ")?.split_once(' ')?;
        let time = (sec.parse().ok()?, decimal(ns)?);
        if !(0..1_000_000_000).contains(&time.1) {
            return None;
        }
        let mut env = Vec::new();
        while lines.peek().is_some_and(|s| s.starts_with("env ")) {
            let (name, value) = lines.next()?.strip_prefix("env ")?.split_once(' ')?;
            if name.is_empty() || (value != "unset" && unhex(value)?.len() != 32) {
                return None;
            }
            env.push((name.to_owned(), value.to_owned()));
        }
        let git = parse_path(lines.next()?, "git", false)?;
        let mut files = Vec::new();
        while lines.peek().is_some_and(|s| s.starts_with("file ")) {
            files.push(parse_path(lines.next()?, "file", false)?);
        }
        let mut trees = Vec::new();
        for line in lines {
            trees.push(parse_path(line, "tree", true)?);
        }
        if !ordered(&files) || !ordered(&trees) {
            return None;
        }
        let record = Self {
            time,
            env,
            git,
            files,
            trees,
        };
        (record.encode() == bytes).then_some(record)
    }
}

fn ordered(paths: &[(PathBuf, Entry)]) -> bool {
    paths.windows(2).all(|p| p[0].0 < p[1].0)
}

fn path_line(kind: &str, (path, entry): &(PathBuf, Entry)) -> String {
    format!(
        "{kind} {} {}\n",
        hex(path.as_os_str().as_bytes()),
        entry.text()
    )
}

fn parse_path(line: &str, kind: &str, relative: bool) -> Option<(PathBuf, Entry)> {
    let (path, stat) = line
        .strip_prefix(kind)?
        .strip_prefix(' ')?
        .split_once(' ')?;
    let bytes = unhex(path)?;
    if bytes.contains(&0) {
        return None;
    }
    let path = PathBuf::from(std::ffi::OsString::from_vec(bytes));
    if relative {
        if path
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
        {
            return None;
        }
    } else if !path.is_absolute() {
        return None;
    }
    Some((path, Entry::parse(stat)?))
}
