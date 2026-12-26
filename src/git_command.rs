//! The one place that starts Git.
//!
//! Git can start programs that its configuration names: a file monitor, hooks,
//! content filters and the transport of a partial clone. An index or a query
//! needs none of them, so every start turns them off. The user's own global and
//! system configuration stays in force where it changes what Git reports.
//!
//! - [`git`] is the builder for every read, and [`isolated`] is the same one
//!   without the Git variables of the caller.
//! - [`status`] adds what `git status` needs. It runs the filter of a file whose
//!   stat data changed, so a content filter of the repository itself is replaced
//!   by an empty one. It writes no index, so Git reaches no index hook.
//! - [`status_on_copy`] is the only start that can write an index, and with it
//!   Git runs `post-index-change`. A hooks path does not reach a hook that the
//!   configuration defines by name, so there is no such start for a repository
//!   that has any `hook` setting of its own.
//!
//! If the settings cannot be read or replaced, there is no `status`, and none
//! later in the same run. A Git before 2.26 cannot say where a setting comes
//! from.
//!
//! The user's own filter is a program that can read the repository's settings
//! too. Only Git LFS is known here: with an `lfs.extension` setting or an alias
//! `lfs` of the repository there is no `status` either.
//!
//! - [`config_reader`] carries no option of its own. Git lists a `-c` option as
//!   part of the configuration, and the status index refuses such a listing.
//!
//! Every option is a `-c` argument, because a Git before 2.31 ignores the
//! `GIT_CONFIG_COUNT` variables.
//!
//! None of these settings reaches a Git that Git itself starts inside a
//! submodule, so a `status` caller also passes `--ignore-submodules=dirty`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
const NO_HOOKS: &str = "core.hooksPath=NUL";
#[cfg(not(windows))]
const NO_HOOKS: &str = "core.hooksPath=/dev/null";

// Git up to 2.35.1 reads any other value, `false` included, as a program.
const NO_MONITOR: &str = "core.fsmonitor=";

thread_local! {
    static UNUSED: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
    /// The canonical roots for which this run refused a `status`.
    static REFUSED: RefCell<BTreeSet<PathBuf>> = const { RefCell::new(BTreeSet::new()) };
}

/// A Git start with the monitor, hooks and lazy fetching off.
pub(crate) fn git() -> Command {
    protected(config_reader())
}

/// [`git`] for a read that no Git variable of the caller may change.
pub(crate) fn isolated() -> Command {
    let mut command = config_reader();
    for (key, _) in std::env::vars_os() {
        let prefix = key.as_encoded_bytes().get(..4);
        if prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"GIT_")) {
            command.env_remove(key);
        }
    }
    protected(command)
}

/// The variables come last, so that no caller's own value takes their place.
fn protected(mut command: Command) -> Command {
    command
        .args(["-c", NO_MONITOR, "-c", NO_HOOKS])
        .env("GIT_NO_LAZY_FETCH", "1")
        // A Git without the name above still refuses every transport.
        .env("GIT_ALLOW_PROTOCOL", "");
    command
}

/// A Git start for a command that reads configuration and no index.
pub(crate) fn config_reader() -> Command {
    Command::new("git")
}

/// [`git`] for a `status` in `root` that writes no index, with the filters of
/// the repository replaced.
///
/// # Errors
///
/// The settings cannot be read or restated, now or earlier in this run. A later
/// answer would hide that the earlier one was missing.
pub(crate) fn status(root: &Path) -> io::Result<Command> {
    let mut command = protected_status(root)?.0;
    command.arg("--no-optional-locks");
    Ok(command)
}

/// A `status` that may write the index, or `None` when the repository has a hook
/// setting of its own. The caller points it at a copy of the index.
///
/// # Errors
///
/// As for [`status`].
pub(crate) fn status_on_copy(root: &Path) -> io::Result<Option<Command>> {
    let (command, hooks) = protected_status(root)?;
    Ok((!hooks).then_some(command))
}

/// The command, and whether the repository has a hook setting.
fn protected_status(root: &Path) -> io::Result<(Command, bool)> {
    // One repository can have two spellings in one run, such as a link to it.
    let key = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if REFUSED.with_borrow(|roots| roots.contains(&key)) {
        return Err(unreadable());
    }
    let build = || {
        let settings = settings(root)?;
        UNUSED.with_borrow_mut(|names| names.extend(unused(&settings)));
        let lfs = |setting: &Setting| !setting.trusted && setting.is_for_git_lfs();
        if settings.iter().any(lfs) {
            return Err(unreadable());
        }
        let mut command = git();
        // A filter `git lfs` without Git LFS would become an alias of a similar name.
        command.args(["-c", "help.autocorrect=0", "-C"]).arg(root);
        for setting in filter_overrides(&settings)? {
            command.arg("-c").arg(setting);
        }
        let hooks = |setting: &Setting| !setting.trusted && setting.is_of_a_hook();
        Ok((command, settings.iter().any(hooks)))
    };
    build().inspect_err(|_| {
        REFUSED.with_borrow_mut(|roots| roots.insert(key));
    })
}

/// Whether this run refused a `status` for any repository, a submodule included.
pub(crate) fn refused_a_status() -> bool {
    REFUSED.with_borrow(|roots| !roots.is_empty())
}

/// The names of the repository's own settings that can start a program and that
/// each [`status`] of this thread left out since the last call, ready to print.
/// A caller that ran `status` needs no Git start of its own.
pub(crate) fn unused_settings() -> Vec<String> {
    UNUSED.take().into_iter().collect()
}

fn unused(settings: &[Setting]) -> impl Iterator<Item = String> + '_ {
    settings
        .iter()
        .filter(|setting| !setting.trusted && setting.is_left_out())
        .map(|setting| printable(&setting.key))
}

struct Setting {
    /// Set by the user or the system, not by the repository.
    trusted: bool,
    key: Vec<u8>,
    /// `None` for a key without a value, which Git reads as true.
    value: Option<Vec<u8>>,
}

impl Setting {
    /// The name and the variable of a setting `filter.name.variable`. Git keeps
    /// the bytes of the name and writes the other two parts in lower case.
    fn filter(&self) -> Option<(&[u8], &[u8])> {
        let rest = self.key.strip_prefix(b"filter.")?;
        let dot = rest.iter().rposition(|b| *b == b'.')?;
        Some((&rest[..dot], &rest[dot + 1..]))
    }

    /// Each variable counts, also an unknown one: a later one can change which
    /// hooks Git runs.
    fn is_of_a_hook(&self) -> bool {
        self.key.starts_with(b"hook.")
    }

    /// Whether the user's own Git LFS filter can start a program that the setting
    /// names. That is the program of an extension, and the alias that Git takes for
    /// `git lfs` when Git LFS is not installed. An empty extension makes Git LFS
    /// fail, so no argument switches it off.
    ///
    /// Git LFS splits the listing at line breaks, so a line inside any value is a
    /// setting for it. An old one, such as 2.5.2, writes each key in lower case, and
    /// there U+0130 becomes an `i`. No other letter of the text has a second form.
    fn is_for_git_lfs(&self) -> bool {
        const EXTENSION: &[u8] = b"lfs.extension.";
        let holds_one = |text: &[u8]| {
            plain_i(text)
                .windows(EXTENSION.len())
                .any(|part| part.eq_ignore_ascii_case(EXTENSION))
        };
        let is_alias = self.key.strip_prefix(b"alias.").is_some_and(|name| {
            // `[alias ""] lfs` and `[alias "lfs"] command` are two more ways to write it.
            let name = name.strip_prefix(b".").unwrap_or(name).to_ascii_lowercase();
            [b"lfs".as_slice(), b"lfs.command"].contains(&name.as_slice())
        });
        is_alias || holds_one(&self.key) || self.value.as_deref().is_some_and(holds_one)
    }

    /// Whether the setting decides which program a `status` starts.
    fn selects_a_program(&self) -> bool {
        [b"core.fsmonitor".as_slice(), b"core.hookspath"].contains(&self.key.as_slice())
            || self.is_of_a_hook()
            || self.is_for_git_lfs()
            || self
                .filter()
                .is_some_and(|(_, variable)| FILTER.contains(&variable))
    }

    /// Whether Git ran without the setting. Of a hook or for Git LFS that is each
    /// one.
    fn is_left_out(&self) -> bool {
        // A word like `false` is no program for a monitor, except for a Git up to
        // 2.35.1, so each value but the empty one counts.
        self.is_of_a_hook()
            || self.is_for_git_lfs()
            || !self.key.ends_with(b".required")
                && match &self.value {
                    Some(value) => !value.is_empty(),
                    None => self.key == b"core.fsmonitor",
                }
    }
}

/// The text with an `i` for each U+0130, whose bytes are `C4 B0`.
fn plain_i(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    for byte in text {
        if *byte == 0xb0 && plain.last() == Some(&0xc4) {
            plain.pop();
            plain.push(b'i');
        } else {
            plain.push(*byte);
        }
    }
    plain
}

const FILTER: [&[u8]; 3] = [b"clean", b"process", b"required"];

/// The settings that [`Setting::selects_a_program`], from one listing of all.
///
/// A pattern of `git config` matches characters of the caller's locale and says
/// "no match" for a name in other bytes, so the choice is made here, on bytes.
fn settings(root: &Path) -> io::Result<Vec<Setting>> {
    let output = config_reader()
        .arg("-C")
        .arg(root)
        .args(["config", "--includes", "--show-scope", "-z", "--list"])
        // The name redirects `git config` alone, so `status` would read other
        // settings than this answer.
        .env_remove("GIT_CONFIG")
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(unreadable());
    }
    parse(&output.stdout)
}

fn parse(bytes: &[u8]) -> io::Result<Vec<Setting>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let body = bytes.strip_suffix(b"\0").ok_or_else(unreadable)?;
    let fields: Vec<&[u8]> = body.split(|b| *b == 0).collect();
    if !fields.len().is_multiple_of(2) {
        return Err(unreadable());
    }
    let mut settings = Vec::new();
    for pair in fields.chunks_exact(2) {
        let (scope, mut entry) = (pair[0], pair[1].splitn(2, |b| *b == b'\n'));
        let key = entry.next().unwrap_or_default();
        // A listing without its scopes puts a setting where a scope belongs.
        if scope.is_empty() || !scope.iter().all(u8::is_ascii_lowercase) || !key.contains(&b'.') {
            return Err(unreadable());
        }
        let setting = Setting {
            trusted: [b"system".as_slice(), b"global", b"command"].contains(&scope),
            key: key.to_vec(),
            value: entry.next().map(<[u8]>::to_vec),
        };
        if setting.selects_a_program() {
            settings.push(setting);
        }
    }
    Ok(settings)
}

/// What the user's own configuration says about one filter, and whether the
/// repository changes it.
#[derive(Default)]
struct Driver {
    replaced: bool,
    clean: Vec<u8>,
    process: Vec<u8>,
    required: Vec<u8>,
}

/// The `name=value` arguments that put the user's own filters back in force.
fn filter_overrides(settings: &[Setting]) -> io::Result<Vec<OsString>> {
    let mut drivers: BTreeMap<&[u8], Driver> = BTreeMap::new();
    for setting in settings {
        let Some((name, variable)) = setting.filter() else {
            continue;
        };
        let driver = drivers.entry(name).or_default();
        if !setting.trusted {
            driver.replaced = true;
            continue;
        }
        let value = setting.value.clone();
        match variable {
            b"clean" => driver.clean = value.unwrap_or_default(),
            b"process" => driver.process = value.unwrap_or_default(),
            _ => driver.required = value.unwrap_or_else(|| b"true".to_vec()),
        }
    }
    let mut overrides = Vec::new();
    for (name, driver) in drivers {
        if !driver.replaced {
            continue;
        }
        // Git stops at a required filter that has no program.
        let off = driver.clean.is_empty() && driver.process.is_empty();
        let required = if off || driver.required.is_empty() {
            b"false".to_vec()
        } else {
            driver.required
        };
        for (variable, value) in [
            ("clean", driver.clean),
            ("process", driver.process),
            ("required", required),
        ] {
            overrides.push(argument(name, variable, &value)?);
        }
    }
    Ok(overrides)
}

/// `filter.name.variable=value` for `-c`. Git ends the key at the first `=`, so
/// a name that holds one would keep its program, and it is refused.
fn argument(name: &[u8], variable: &str, value: &[u8]) -> io::Result<OsString> {
    if name.contains(&b'=') {
        return Err(unreadable());
    }
    native([b"filter.", name, b".", variable.as_bytes(), b"=", value].concat())
}

/// A setting's name with every character that could change a terminal line
/// escaped, because the repository chooses it.
fn printable(key: &[u8]) -> String {
    if key
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
    {
        String::from_utf8_lossy(key).into_owned()
    } else {
        format!("\"{}\"", key.escape_ascii())
    }
}

fn native(bytes: Vec<u8>) -> io::Result<OsString> {
    #[cfg(unix)]
    let text =
        Ok::<_, std::string::FromUtf8Error>(std::os::unix::ffi::OsStringExt::from_vec(bytes));
    #[cfg(not(unix))]
    let text = String::from_utf8(bytes).map(OsString::from);
    text.map_err(|_| unreadable())
}

fn unreadable() -> io::Error {
    io::Error::other("unreadable git program settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides(listing: &[u8]) -> Vec<OsString> {
        filter_overrides(&parse(listing).unwrap()).unwrap()
    }

    #[test]
    fn git_settings_ac_1_every_start_turns_the_programs_off() {
        let command = git();
        let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args[..3], ["-c", "core.fsmonitor=", "-c"]);
        assert!(["core.hooksPath=/dev/null", "core.hooksPath=NUL"].contains(&args[3]));
        let env: Vec<_> = command.get_envs().collect();
        assert!(env.contains(&("GIT_NO_LAZY_FETCH".as_ref(), Some("1".as_ref()))));
        assert!(env.contains(&("GIT_ALLOW_PROTOCOL".as_ref(), Some("".as_ref()))));
        assert_eq!(config_reader().get_args().count(), 0);
    }

    #[test]
    fn git_settings_ac_1_a_repository_filter_is_replaced() {
        assert_eq!(
            overrides(b"local\0filter.a b.c.clean\nrun me\0worktree\0filter.a b.c.required\0"),
            [
                "filter.a b.c.clean=",
                "filter.a b.c.process=",
                "filter.a b.c.required=false",
            ]
        );
        assert_eq!(overrides(b"other\0filter.x.process\nrun\0").len(), 3);
    }

    #[test]
    fn git_settings_ac_2_the_users_filter_keeps_its_value() {
        let user = b"global\0filter.x.clean\nmine\0global\0filter.x.required\ntrue\0";
        assert!(overrides(user).is_empty());
        let both = [user.as_slice(), b"local\0filter.x.clean\ntheirs\0"].concat();
        assert_eq!(
            overrides(&both),
            [
                "filter.x.clean=mine",
                "filter.x.process=",
                "filter.x.required=true",
            ]
        );
    }

    #[test]
    fn git_settings_ac_1_a_filter_that_no_argument_can_name_is_refused() {
        let filter = parse(b"local\0filter.a=b.clean\nrun\0").unwrap();
        assert!(filter_overrides(&filter).is_err());
        let user = parse(b"global\0filter.a=b.clean\nmine\0").unwrap();
        assert!(filter_overrides(&user).unwrap().is_empty());
    }

    #[test]
    fn git_settings_ac_2_each_setting_that_was_switched_off_is_named() {
        let listing = b"local\0core.hookspath\nhooks\0local\0filter.x.clean\nfalse\0\
            local\0filter.x.process\n\0local\0filter.x.required\ntrue\0\
            local\0core.fsmonitor\0global\0filter.mine.clean\nrun\0\
            local\0core.bare\nfalse\0local\0filter.clean\nrun\0";
        let names: Vec<_> = unused(&parse(listing).unwrap()).collect();
        assert_eq!(
            names,
            ["core.hookspath", "filter.x.clean", "core.fsmonitor"]
        );
        for (value, count) in [("", 0), ("false", 1), ("OFF", 1), ("0", 1)] {
            let listing = format!("local\0core.fsmonitor\n{value}\0");
            let named = unused(&parse(listing.as_bytes()).unwrap()).count();
            assert_eq!(named, count, "{value:?}");
        }
    }

    #[test]
    fn git_settings_ac_1_a_cut_listing_is_refused() {
        for bad in [
            b"local\0filter.x.clean\nrun".as_slice(),
            b"local\0",
            b"local\0filter.x.clean\nrun\0local\0",
            b"\0",
            // Git without the scope of each setting, or without the zero bytes.
            b"core.bare\nfalse\0filter.x.clean\nrun\0",
            b"local\tfilter.x.clean=run\n",
            b"local\0filter\0",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(parse(b"").unwrap().is_empty());
    }

    #[test]
    fn git_settings_ac_1_each_hook_setting_of_the_repository_counts() {
        let hooks = |listing: &str| {
            let settings = parse(listing.as_bytes()).unwrap();
            let own = |setting: &&Setting| !setting.trusted && setting.is_of_a_hook();
            (
                settings.iter().filter(own).count(),
                unused(&settings).count(),
            )
        };
        for key in [
            "hook.x.command\nrun",
            "hook.x.event\n",
            "hook.x.enabled\nfalse",
            "hook.x.parallel\ntrue",
            "hook.x.future",
            "hook.a=b.command\nrun",
            "hook..command\nrun",
            "hook.post-index-change.enabled\ntrue",
            "hook.jobs\n2",
        ] {
            for scope in ["local", "worktree", "submodule", "unknown"] {
                assert_eq!(hooks(&format!("{scope}\0{key}\0")), (1, 1), "{key:?}");
            }
            for scope in ["system", "global", "command"] {
                assert_eq!(hooks(&format!("{scope}\0{key}\0")), (0, 0), "{key:?}");
            }
        }
        assert_eq!(hooks("local\0hooks.mailinglist\nx\0"), (0, 0));
    }

    #[test]
    fn git_settings_ac_1_each_setting_for_git_lfs_counts() {
        let named = |listing: &str| {
            let settings = parse(listing.as_bytes()).unwrap();
            unused(&settings).collect::<Vec<_>>()
        };
        for (entry, name) in [
            ("lfs.extension.x.clean\nrun", "lfs.extension.x.clean"),
            ("lfs.extension.x.smudge\nrun", "lfs.extension.x.smudge"),
            ("lfs.extension.x.priority\n0", "lfs.extension.x.priority"),
            ("lfs.extension.x.clean\n", "lfs.extension.x.clean"),
            ("lfs.extension.x.future", "lfs.extension.x.future"),
            ("lfs.Extension.x.clean\nrun", "lfs.Extension.x.clean"),
            (
                "lfs.extension.a=b.clean\nrun",
                "\"lfs.extension.a=b.clean\"",
            ),
            ("user.name\na\nlfs.extension.x.clean=run", "user.name"),
            ("user.name\n\n\nlfs.extension.x.clean=run\nb", "user.name"),
            ("user.name\na\r\nLFS.Extension.x.clean=run", "user.name"),
            ("user.name\nlfs.extension.x.clean=run", "user.name"),
            ("a.b\nlfs.extension.x.clean=c.d\n", "a.b"),
            (
                "lfs.extens\u{130}on.x.clean\nrun",
                "\"lfs.extens\\xc4\\xb0on.x.clean\"",
            ),
            ("user.name\na\nlfs.EXTENS\u{130}ON.x.clean=run", "user.name"),
            ("alias.lfs\n!run", "alias.lfs"),
            ("alias.lfs.command\n!run", "alias.lfs.command"),
            ("alias..lfs\n!run", "alias..lfs"),
        ] {
            for scope in ["local", "worktree", "submodule", "unknown"] {
                assert_eq!(named(&format!("{scope}\0{entry}\0")), [name], "{entry:?}");
            }
            for scope in ["system", "global", "command"] {
                assert!(
                    named(&format!("{scope}\0{entry}\0")).is_empty(),
                    "{entry:?}"
                );
            }
        }
        for entry in [
            "lfs.repositoryformatversion\n0",
            "lfs.https://example.invalid/r.access\nbasic",
            "lfs.extensions\nx",
            "user.name\nlfs.extension",
            "alias.lfsx\n!run",
            "alias.lfs.x\n!run",
        ] {
            assert!(named(&format!("local\0{entry}\0")).is_empty(), "{entry:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn git_settings_ac_1_a_name_keeps_its_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let listing = b"local\0filter.caf\xe9.clean\nrun\0local\0hook.caf\xe9.command\nrun\0";
        assert_eq!(
            overrides(listing)[0].as_bytes(),
            b"filter.caf\xe9.clean=".as_slice()
        );
        let names: Vec<_> = unused(&parse(listing).unwrap()).collect();
        assert_eq!(
            names,
            ["\"filter.caf\\xe9.clean\"", "\"hook.caf\\xe9.command\""]
        );
    }

    #[test]
    fn git_settings_ac_2_a_printed_name_stays_on_its_line() {
        assert_eq!(printable(b"filter.lfs.clean"), "filter.lfs.clean");
        assert_eq!(
            printable(b"filter.a\x1b[2J.clean"),
            "\"filter.a\\x1b[2J.clean\""
        );
    }
}
