use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
const NULL: &str = "NUL";
#[cfg(not(windows))]
const NULL: &str = "/dev/null";

pub(super) struct Entry {
    pub path: PathBuf,
    pub symlink: bool,
}

fn command(owner: &Path) -> Command {
    let mut command = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key
            .as_encoded_bytes()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"GIT_"))
        {
            command.env_remove(key);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", NULL)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(crate::repo::git_path(owner).as_ref())
        .args(["--no-optional-locks", "--literal-pathspecs", "--git-dir"])
        .arg(crate::repo::git_path(&owner.join(".git")).as_os_str())
        .arg("--work-tree")
        .arg(crate::repo::git_path(owner).as_os_str())
        .args([
            "-c",
            "core.fsmonitor=false",
            "ls-files",
            "--cached",
            "--stage",
            "--full-name",
            "-z",
        ])
        .stdin(Stdio::null());
    command
}

pub(super) fn entries(owner: &Path) -> Result<Vec<Entry>, ()> {
    query(command(owner).output())
}

fn query(output: std::io::Result<std::process::Output>) -> Result<Vec<Entry>, ()> {
    let output = output.map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    parse(&output.stdout)
}

#[cfg(unix)]
fn native(bytes: &[u8]) -> Result<OsString, ()> {
    use std::os::unix::ffi::OsStringExt;
    Ok(OsString::from_vec(bytes.to_vec()))
}

#[cfg(not(unix))]
fn native(bytes: &[u8]) -> Result<OsString, ()> {
    Ok(std::str::from_utf8(bytes).map_err(|_| ())?.into())
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Entry>, ()> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.last() != Some(&0) {
        return Err(());
    }
    bytes[..bytes.len() - 1]
        .split(|b| *b == 0)
        .map(record)
        .collect()
}

fn record(bytes: &[u8]) -> Result<Entry, ()> {
    let tab = bytes.iter().position(|b| *b == b'\t').ok_or(())?;
    let prefix: Vec<_> = bytes[..tab].split(|b| *b == b' ').collect();
    if prefix.len() != 3
        || ![b"100644".as_slice(), b"100755", b"120000", b"160000"].contains(&prefix[0])
        || ![40, 64].contains(&prefix[1].len())
        || !prefix[1].iter().all(u8::is_ascii_hexdigit)
        || ![b"0".as_slice(), b"1", b"2", b"3"].contains(&prefix[2])
    {
        return Err(());
    }
    let name = &bytes[tab + 1..];
    if name.is_empty()
        || name
            .split(|b| *b == b'/')
            .any(|p| p.is_empty() || p == b"." || p == b"..")
    {
        return Err(());
    }
    #[cfg(windows)]
    if name.contains(&b'\\') {
        return Err(());
    }
    let path = PathBuf::from(native(name)?);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(());
    }
    Ok(Entry {
        path,
        symlink: prefix[0] == b"120000",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracked_sqlite_store_ac_5_strict_complete_records() {
        let valid = format!("100644 {} 0\t.scout/cache.db\0", "a".repeat(40));
        assert_eq!(parse(valid.as_bytes()).unwrap().len(), 1);
        for bad in [
            valid.trim_end_matches('\0').to_owned(),
            format!("{valid}bad\0"),
            valid.replace("100644", "040000"),
            valid.replace(" 0\t", " 4\t"),
            valid.replace(".scout/cache.db", "../cache.db"),
            valid.replace(".scout/cache.db", "/cache.db"),
            valid.replace(".scout/cache.db", "a//cache.db"),
            valid.replace(&"a".repeat(40), "xyz"),
        ] {
            assert!(parse(bad.as_bytes()).is_err(), "{bad:?}");
        }
        assert!(parse(b"\0").is_err());
    }

    #[test]
    fn tracked_sqlite_store_ac_4_native_records_and_unmerged_stages() {
        let mut data = Vec::new();
        for stage in 1..=3 {
            data.extend_from_slice(
                format!("120000 {} {stage}\ta\tb\n[é]\0", "0".repeat(64)).as_bytes(),
            );
        }
        assert_eq!(parse(&data).unwrap().len(), 3);
        #[cfg(unix)]
        {
            let mut native = format!("100644 {} 0\t", "a".repeat(40)).into_bytes();
            native.extend_from_slice(b"name-\xff\0");
            assert!(parse(&native).is_ok());
        }
    }

    #[test]
    fn tracked_sqlite_store_ac_5_runner_errors_and_unparseable_output() {
        assert!(query(
            crate::test_process::clean_command("devscout-nonexistent-git-executable").output()
        )
        .is_err());
        let mut failed = crate::test_process::clean_command(std::env::current_exe().unwrap());
        failed.arg("--invalid-test-runner-argument");
        assert!(query(failed.output()).is_err());
        let mut malformed = crate::test_process::clean_command(std::env::current_exe().unwrap());
        malformed.arg("--list");
        assert!(query(malformed.output()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn tracked_sqlite_store_ac_4_native_owner_argv_is_reversible() {
        use std::os::unix::ffi::OsStringExt;
        let owner = PathBuf::from(OsString::from_vec(b"/native-\xff".to_vec()));
        let query = command(&owner);
        assert_eq!(query.get_current_dir(), Some(owner.as_path()));
        let args: Vec<_> = query.get_args().collect();
        assert!(args.contains(&owner.as_os_str()));
        assert!(args.contains(&owner.join(".git").as_os_str()));
    }
}
