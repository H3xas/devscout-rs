//! Capture once from Git; subsequent validation uses filesystem stats and environment only.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use sha2::{Digest, Sha256};

use super::{frame, listing, pair, split};
use listing::Origin;
use record::Entry;
pub(super) use record::Record;

mod record;

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn environment(env: Env<'_>) -> Option<Vec<(String, String)>> {
    let mut names: Vec<String> = [
        "HOME",
        "XDG_CONFIG_HOME",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_CONFIG_NOSYSTEM",
        "GIT_ATTR_NOSYSTEM",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG",
        "GIT_CONFIG_COUNT",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if let Some(count) = env("GIT_CONFIG_COUNT") {
        let count: usize = pair::decimal(count.to_str()?)?;
        if count > 1024 {
            return None;
        }
        for n in 0..count {
            names.extend([
                format!("GIT_CONFIG_KEY_{n}"),
                format!("GIT_CONFIG_VALUE_{n}"),
            ]);
        }
    }
    #[cfg(target_os = "macos")]
    names.push("DEVELOPER_DIR".into());
    Some(
        names
            .into_iter()
            .map(|name| {
                let value = env(&name).map_or_else(
                    || "unset".into(),
                    |v| pair::hex(&Sha256::digest(v.as_bytes())),
                );
                (name, value)
            })
            .collect(),
    )
}

pub(super) fn executable(env: Env<'_>) -> Option<PathBuf> {
    for dir in std::env::split_paths(&env("PATH")?) {
        let path = std::path::absolute(dir.join("git")).ok()?;
        if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0) {
            return Some(path);
        }
    }
    None
}

impl Record {
    pub(super) fn matches(&self, root: &Path, env: Env<'_>) -> bool {
        if env("GIT_ATTR_SOURCE").is_some()
            || environment(env).as_ref() != Some(&self.env)
            || executable(env).as_ref() != Some(&self.git.0)
        {
            return false;
        }
        let valid = |path: &Path, entry: &Entry| {
            !entry.racy(self.time.0) && Entry::read(path).as_ref() == Some(entry)
        };
        valid(&self.git.0, &self.git.1)
            && self.files.iter().all(|(p, e)| valid(p, e))
            && self
                .trees
                .iter()
                .all(|(p, e)| valid(&root.join(p).join(".gitattributes"), e))
    }
}

fn run(root: &Path, args: &[&str], remove: &str) -> Option<Output> {
    crate::git_command::config_reader()
        .arg("-C")
        .arg(root)
        .args(args)
        .env_remove(remove)
        .stdin(Stdio::null())
        .output()
        .ok()
}

pub(super) fn system_path(output: &Output) -> Option<Option<PathBuf>> {
    if output.status.success() {
        let value = output.stdout.strip_suffix(b"\n")?;
        if value.contains(&b'\n') || value.contains(&0) {
            return None;
        }
        let path = PathBuf::from(OsStr::from_bytes(value));
        return path.is_absolute().then_some(Some(path));
    }
    (output.status.code() == Some(129)
        && output.stdout.is_empty()
        && output
            .stderr
            .split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"usage: git var ")))
    .then_some(None)
}

fn output_path(output: &Output) -> Option<PathBuf> {
    if !output.status.success() {
        return None;
    }
    let bytes = output.stdout.strip_suffix(b"\n")?;
    if bytes.contains(&b'\n') || bytes.contains(&0) {
        return None;
    }
    let path = PathBuf::from(OsStr::from_bytes(bytes));
    path.is_absolute().then_some(path)
}

pub(super) fn capture(
    root: &Path,
    git_dir: &Path,
    common: &Path,
    index: &[u8],
    snapshot: &std::fs::Metadata,
    env: Env<'_>,
) -> Option<Record> {
    if env("GIT_ATTR_SOURCE").is_some() {
        return None;
    }
    let values = environment(env)?;
    let git = executable(env)?;
    let config = run(
        root,
        &["config", "--list", "--show-origin", "-z"],
        "GIT_CONFIG",
    )?;
    if !config.status.success() {
        return None;
    }
    let command_env = env("GIT_CONFIG_COUNT").is_some() || env("GIT_CONFIG_PARAMETERS").is_some();
    let listing = listing::parse(&config.stdout, root, command_env)?;
    let exec_path = output_path(&run(root, &["--exec-path"], "GIT_EXEC_PATH")?)?;
    let prefix = exec_path.parent()?.parent()?;
    let system = system_path(&run(
        root,
        &["var", "GIT_ATTR_SYSTEM"],
        "GIT_ATTR_NOSYSTEM",
    )?)?;
    let paths = candidates(root, git_dir, common, prefix, system, &listing, env)?;
    let tree = tree_candidates(index, common)?;
    Some(Record {
        time: (snapshot.ctime(), snapshot.ctime_nsec()),
        env: values,
        git: (git.clone(), Entry::read(&git)?),
        files: stat_paths(paths)?,
        trees: tree
            .into_iter()
            .map(|p| {
                Some((
                    p.clone(),
                    Entry::read(&root.join(&p).join(".gitattributes"))?,
                ))
            })
            .collect::<Option<_>>()?,
    })
}

fn stat_paths(paths: BTreeSet<PathBuf>) -> Option<Vec<(PathBuf, Entry)>> {
    paths
        .into_iter()
        .map(|p| Some((p.clone(), Entry::read(&p)?)))
        .collect()
}

fn candidates(
    root: &Path,
    git_dir: &Path,
    common: &Path,
    prefix: &Path,
    system: Option<PathBuf>,
    listing: &[listing::Item],
    env: Env<'_>,
) -> Option<BTreeSet<PathBuf>> {
    let home = env("HOME").map(|home| {
        if home.is_empty() {
            PathBuf::from("/")
        } else {
            root.join(home)
        }
    });
    let home = home.as_deref().map(Path::as_os_str);
    let xdg = env("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(|xdg| root.join(xdg))
        .or_else(|| home.map(|h| Path::new(h).join(".config")))?;
    let mut attrs = BTreeSet::from([
        PathBuf::from("/etc/gitattributes"),
        prefix.join("etc/gitattributes"),
        prefix.join("share/git-core/gitattributes"),
    ]);
    attrs.extend(system);
    let mut paths = attrs
        .iter()
        .map(|p| p.parent().map(|p| p.join("gitconfig")))
        .collect::<Option<BTreeSet<_>>>()?;
    paths.extend(attrs);
    paths.extend([
        common.join("info/attributes"),
        common.join("config"),
        git_dir.join("config.worktree"),
        xdg.join("git/attributes"),
    ]);
    if let Some(system) = env("GIT_CONFIG_SYSTEM") {
        paths.insert(root.join(system));
    }
    if let Some(global) = env("GIT_CONFIG_GLOBAL") {
        paths.insert(root.join(global));
    } else {
        paths.extend([Path::new(home?).join(".gitconfig"), xdg.join("git/config")]);
    }
    for item in listing {
        if item.key == "attr.tree" {
            return None;
        }
        if let Origin::File(path) = &item.origin {
            paths.insert(path.clone());
        }
        let include = item.key == "include.path"
            || item.key.starts_with("includeif.") && item.key.ends_with(".path");
        if include || item.key == "core.attributesfile" {
            let base = if include {
                match &item.origin {
                    Origin::File(p) => p.parent(),
                    Origin::Environment => None,
                }
            } else {
                Some(root)
            };
            paths.insert(listing::expand(item.value.as_deref()?, base, home, prefix)?);
        }
        if item.key.starts_with("includeif.onbranch:") {
            paths.insert(git_dir.join("HEAD"));
        }
    }
    #[cfg(target_os = "macos")]
    paths.insert(PathBuf::from("/var/db/xcode_select_link"));
    paths
        .into_iter()
        .map(|p| std::path::absolute(p).ok())
        .collect()
}

fn tree_candidates(index: &[u8], common: &Path) -> Option<BTreeSet<PathBuf>> {
    let frame = split::resolve(frame::parse(index).ok()?, common).ok()?;
    let mut paths = BTreeSet::from([PathBuf::new()]);
    for entry in frame.entries {
        let path = Path::new(OsStr::from_bytes(&entry.path));
        if path
            .components()
            .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            return None;
        }
        let mut dir = if entry.path.ends_with(b"/") {
            Some(path)
        } else {
            path.parent()
        };
        while let Some(parent) = dir {
            if !paths.insert(parent.to_path_buf()) {
                break;
            }
            dir = parent.parent();
        }
    }
    Some(paths)
}
