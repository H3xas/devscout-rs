//! Which programs a repository's own Git settings can start through devscout:
//! none. Each case first shows that plain Git starts the program, so a marker
//! that stays away is an answer and not a broken fixture.

mod test_process;

#[path = "freshness_fixture/mod.rs"]
mod fixture;

use std::fs;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use fixture::{git, state_of, stdout_of, Fixture};
#[cfg(unix)]
use std::process::Stdio;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rust_sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn git_settings_ac_1_only_the_builder_starts_git() {
    let mut files = Vec::new();
    rust_sources(&repository().join("src"), &mut files);
    assert!(files.len() > 100, "the scan read too few sources");
    let start = ["Command", "::new(\"git\")"].concat();
    let starts: Vec<_> = files
        .iter()
        .filter(|path| fs::read_to_string(path).unwrap().contains(&start))
        .collect();
    assert_eq!(starts, [&repository().join("src/git_command.rs")]);
}

#[test]
fn git_settings_ac_1_documents_name_the_build() {
    for page in ["SECURITY.md", "docs/guides/compiler-facts.md"] {
        let text = fs::read_to_string(repository().join(page)).unwrap();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            text.contains("`compiler-facts run` starts the repository's own build"),
            "{page} does not say what the command starts"
        );
    }
}

#[cfg(unix)]
const CS: &str = "namespace App\n{\n    public class Svc { public static void Run() { } }\n    public class Caller { public void Go() { Svc.Run(); } }\n}\n";

/// A script that leaves a marker and copies its input, so it can stand in for
/// a monitor, a hook, a filter or a transport command.
#[cfg(unix)]
struct Program {
    path: String,
    marker: test_process::TestPath,
}

#[cfg(unix)]
impl Program {
    fn new(fx: &Fixture, name: &str, body: &str) -> Program {
        use std::os::unix::fs::PermissionsExt;
        let marker = fx.base.join(format!("{name}.ran"));
        let path = fx.base.join(name);
        let text = format!("#!/bin/sh\necho ran >> '{}'\n{body}\n", marker.display());
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Program {
            path: path.to_str().unwrap().to_string(),
            marker,
        }
    }

    /// Whether the program ran since the last question.
    fn ran(&self) -> bool {
        fs::remove_file(&self.marker).is_ok()
    }
}

/// Gives every C# file a new modification time and the same bytes, which makes
/// `git status` read the content again through its filter.
#[cfg(unix)]
fn touch(dir: &Path) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STEP: AtomicU64 = AtomicU64::new(100);
    let step = STEP.fetch_add(10, Ordering::Relaxed);
    let time = std::time::SystemTime::now() - std::time::Duration::from_secs(step);
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "cs") {
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(time).unwrap();
        }
    }
}

/// Plain Git, which may fail: some programs here answer with nothing useful.
#[cfg(unix)]
fn plain(dir: &Path, args: &[&str], env: &[(&str, &str)]) {
    use std::io::Write;
    let mut child = test_process::git_command()
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("git must run");
    // The question of `credential fill`. Another command does not read it.
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(b"protocol=https\nhost=example.invalid\n\n");
    drop(stdin);
    child.wait_with_output().unwrap();
}

#[cfg(unix)]
fn plain_status(dir: &Path) {
    plain(dir, &["status"], &[]);
}

#[cfg(unix)]
fn mapped(prefix: &str) -> Fixture {
    let files = [("src/Svc.cs", CS), (".gitattributes", "*.cs filter=x\n")];
    Fixture::mapped(prefix, &files).0
}

/// Runs each command that starts Git and asserts that `program` stays off.
#[cfg(unix)]
fn assert_never_runs(fx: &Fixture, program: &Program, touched: &Path) {
    assert_none_runs(fx, &[program], touched, &[]);
}

#[cfg(unix)]
fn assert_none_runs(fx: &Fixture, programs: &[&Program], touched: &Path, env: &[(&str, &str)]) {
    let started = || {
        let ran = programs.iter().filter(|program| program.ran());
        ran.map(|program| program.path.clone()).collect::<Vec<_>>()
    };
    let commands: &[&[&str]] = &[
        &["map", "."],
        &["find", "Svc"],
        &["refs", "Svc.Run"],
        &["read", "Svc.Run"],
        &["impact", "Svc.Run"],
        &["tests", "Svc.Run"],
        &["compiler-facts", "status"],
    ];
    for command in commands {
        touch(touched);
        let mut start = fx.devscout_in(&fx.root);
        let out = start.args(*command).envs(env.iter().copied()).output();
        assert_eq!(started(), [""; 0], "{command:?}: {out:?}");
    }
    touch(touched);
    read_hook(fx, env);
    assert_eq!(started(), [""; 0], "the read hook");
}

#[cfg(unix)]
fn read_hook(fx: &Fixture, env: &[(&str, &str)]) {
    use std::io::Write;
    let file = fx.root.join("src/Svc.cs");
    let lines = CS.lines().count();
    let payload = serde_json::json!({
        "session_id": "settings",
        "tool_name": "Read",
        "tool_input": { "file_path": file.to_str().unwrap() },
        "tool_response": { "type": "text", "file": {
            "filePath": file.to_str().unwrap(), "content": CS,
            "numLines": lines, "startLine": 1, "totalLines": lines,
        } },
    });
    let mut child = fx
        .devscout_in(&fx.root)
        .args(["hook", "read"])
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("devscout must run");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(payload.to_string().as_bytes()).unwrap();
    drop(stdin);
    assert!(child.wait_with_output().unwrap().status.success());
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_monitor() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-monitor");
        let program = Program::new(&fx, "monitor", "exit 1");
        git(&fx.root, &["config", "core.fsmonitor", &program.path]);
        plain_status(&fx.root);
        assert!(program.ran(), "plain Git does not start the monitor");
        assert_never_runs(&fx, &program, &fx.root.join("src"));
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_local_filter() {
    crate::test_process::run_test(None, || {
        for (key, body) in [("clean", "cat"), ("process", "exit 1")] {
            let fx = mapped(&format!("settings-filter-{key}"));
            let src = fx.root.join("src");
            let program = Program::new(&fx, "filter", body);
            // An included file is a setting of the repository too.
            let included = fx.base.join("included");
            let text = format!("[filter \"x\"]\n\t{key} = {}\n", program.path);
            fs::write(&included, text).unwrap();
            let included = included.to_str().unwrap().to_string();
            git(&fx.root, &["config", "include.path", &included]);
            git(&fx.root, &["config", "filter.x.required", "true"]);
            touch(&src);
            plain_status(&fx.root);
            assert!(program.ran(), "plain Git does not start {key}");
            assert_never_runs(&fx, &program, &src);
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_index_hook() {
    crate::test_process::run_test(None, || {
        for elsewhere in [false, true] {
            let fx = mapped(&format!("settings-hook-{elsewhere}"));
            let src = fx.root.join("src");
            let program = Program::new(&fx, "hook", "cat");
            let hooks = if elsewhere {
                let dir = fx.base.join("hooks");
                let path = dir.to_str().unwrap().to_string();
                git(&fx.root, &["config", "core.hooksPath", &path]);
                dir
            } else {
                fx.root.join(".git/hooks")
            };
            fs::create_dir_all(&hooks).unwrap();
            fs::copy(&program.path, hooks.join("post-index-change")).unwrap();
            touch(&src);
            plain_status(&fx.root);
            assert!(program.ran(), "plain Git does not start the hook");
            assert_never_runs(&fx, &program, &src);
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_submodule() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-submodule");
        let source = Fixture::empty("settings-submodule-source");
        source.write("Inner.cs", "public class Inner { }\n");
        source.write(".gitattributes", "*.cs filter=x\n");
        source.commit_all("inner");
        let from = source.root.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        git(&fx.root, &["-c", allow, "submodule", "add", from, "sub"]);
        fx.commit_all("add submodule");
        let sub = fx.root.join("sub");
        for (key, body) in [("core.fsmonitor", "exit 1"), ("filter.x.clean", "cat")] {
            let program = Program::new(&fx, "inner", body);
            git(&sub, &["config", key, &program.path]);
            touch(&sub);
            plain_status(&fx.root);
            assert!(program.ran(), "plain Git does not start {key} inside");
            assert_never_runs(&fx, &program, &sub);
            git(&sub, &["config", "--unset", key]);
        }
        // The stand-in for an older Git cannot tell one repository from another.
        if names_hooks() {
            let program = Program::new(&fx, "inner-hook", "exit 0");
            git(&sub, &["config", "hook.x.command", &program.path]);
            git(&sub, &["config", "hook.x.event", "post-index-change"]);
            touch(&sub);
            plain_status(&sub);
            assert!(program.ran(), "plain Git does not start the hook inside");
            assert_never_runs(&fx, &program, &sub);
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_partial_clone() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-partial");
        let program = Program::new(&fx, "transport", "exit 1");
        let url = format!("file://{}", fx.base.join("elsewhere").display());
        for (key, value) in [
            ("core.repositoryFormatVersion", "1"),
            ("extensions.partialClone", "origin"),
            ("remote.origin.promisor", "true"),
            ("remote.origin.url", url.as_str()),
            ("remote.origin.uploadpack", program.path.as_str()),
        ] {
            git(&fx.root, &["config", key, value]);
        }
        // A tree that only the remote has, so a status has to ask for it.
        let tree = git(&fx.root, &["rev-parse", "HEAD^{tree}"]);
        fx.write("src/Later.cs", "public class Later { }\n");
        fx.commit_all("later");
        git(&fx.root, &["read-tree", &tree]);
        let missing = git(&fx.root, &["rev-parse", "HEAD^{tree}"]);
        let object = format!(".git/objects/{}/{}", &missing[..2], &missing[2..]);
        fs::remove_file(fx.root.join(object)).unwrap();
        plain_status(&fx.root);
        assert!(program.ran(), "plain Git does not start the transport");
        let answer = fx.run(&["refs", "Svc.Run", "--json"]);
        assert_eq!(state_of(&answer), "unknown", "{answer:?}");
        assert_never_runs(&fx, &program, &fx.root.join("src"));
    })
}

/// A `git` that executes `body` before the real one, and the `PATH` that finds it.
#[cfg(unix)]
fn stand_in(fx: &Fixture, body: &str) -> (Program, String) {
    let real = test_process::clean_command("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let bin = fx.base.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let shim = format!("{body}\nexec '{}' \"$@\"", real.trim());
    let shim = Program::new(fx, "bin/git", &shim);
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    (shim, path)
}

#[cfg(unix)]
fn run_behind(fx: &Fixture, body: &str, args: &[&str]) -> std::process::Output {
    let (shim, path) = stand_in(fx, body);
    let out = fx
        .devscout_in(&fx.root)
        .args(args)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(shim.ran(), "the stand-in did not run");
    out
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_unreadable_filters_stop_the_status() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-unreadable");
        let (status, asked) = (fx.base.join("status.ran"), fx.base.join("asked"));
        for answer in [
            "exit 3",
            "exit 1",
            "exit 129",
            "printf 'core.bare\\nfalse\\0'; exit 0",
            "printf 'local\\tcore.bare=false\\n'; exit 0",
            "printf 'local\\0core.bare\\nfalse'; exit 0",
        ] {
            // Only the first question fails, so another one would find an answer.
            let body = format!(
                "for word; do case \"$word\" in --show-scope) if [ ! -e '{0}' ]; then : > '{0}'; {answer}; fi;; status) echo ran >> '{1}';; esac; done",
                asked.display(),
                status.display(),
            );
            let out = run_behind(&fx, &body, &["refs", "Svc.Run", "--json"]);
            assert_eq!(state_of(&out), "unknown", "{answer}: {out:?}");
            assert!(!status.exists(), "{answer}: status ran anyway");
            fs::remove_file(&asked).unwrap();
        }
    })
}

/// A refusal ends every later status of the same `map`, wherever it comes first.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_refusal_ends_the_status_reads_of_map() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-refused-map");
        let (asked, status) = (fx.base.join("asked"), fx.base.join("status.ran"));
        for (failing, reads) in [(1, 0), (2, 1)] {
            let body = format!(
                "for word; do case \"$word\" in --show-scope) echo x >> '{0}'; [ $(wc -l < '{0}') -ne {failing} ] || exit 3;; status) echo ran >> '{1}';; esac; done",
                asked.display(),
                status.display(),
            );
            let out = run_behind(&fx, &body, &["map", "."]);
            assert!(out.status.success(), "{out:?}");
            let ran = fs::read_to_string(&status).unwrap_or_default();
            assert_eq!(ran.lines().count(), reads, "refusal {failing}");
            let answer = fx.run(&["refs", "Svc.Run", "--json"]);
            assert_eq!(state_of(&answer), "unknown", "{failing}: {answer:?}");
            let _ = fs::remove_file(&status);
            fs::remove_file(&asked).unwrap();
        }
        assert!(fx.run(&["map", "."]).status.success());
        let answer = fx.run(&["refs", "Svc.Run", "--json"]);
        assert_eq!(state_of(&answer), "fresh", "{answer:?}");
    })
}

/// A link to the repository is the same repository, and another one is not.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_refusal_counts_for_each_spelling_of_the_root() {
    use std::io::Write;
    crate::test_process::run_test(None, || {
        let (fx, other) = (mapped("settings-spelling"), mapped("settings-another"));
        let link = fx.base.join("link");
        std::os::unix::fs::symlink(&fx.root, &link).unwrap();
        let (asked, status) = (fx.base.join("asked"), fx.base.join("status.ran"));
        let body = format!(
            "for word; do case \"$word\" in --show-scope) if [ ! -e '{0}' ]; then : > '{0}'; exit 3; fi;; status) echo x >> '{1}';; esac; done",
            asked.display(),
            status.display(),
        );
        let (_, path) = stand_in(&fx, &body);
        let mut child = fx
            .devscout_in(&fx.root)
            .arg("batch")
            .env("SCOUT_EXPERIMENTAL", "batch")
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for dir in [fx.root.as_path(), link.as_path(), other.root.as_path()] {
            let line =
                serde_json::json!(["-C", dir.to_str().unwrap(), "refs", "Svc.Run", "--json"]);
            writeln!(stdin, "{line}").unwrap();
        }
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let states: Vec<_> = text
            .lines()
            .map(|line| {
                let record: serde_json::Value = serde_json::from_str(line).unwrap();
                let answer = record["stdout"].as_str().unwrap();
                let answer: serde_json::Value = serde_json::from_str(answer).unwrap();
                answer["freshness"]["state"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(states, ["unknown", "unknown", "fresh"], "{text}");
        let ran = fs::read_to_string(&status).unwrap();
        assert_eq!(ran.lines().count(), 1, "only the other repository has one");
    })
}

/// The caller's own Git variables take the place of none that devscout sets.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_every_start_keeps_the_transports_off() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-inherited");
        let (log, content) = (fx.base.join("log"), fx.root.join("content.db"));
        let body = format!(
            "case \"$*\" in *core.hooksPath=*) echo \"[$GIT_ALLOW_PROTOCOL][$GIT_NO_LAZY_FETCH] $*\" >> '{}';; esac",
            log.display()
        );
        let (_, path) = stand_in(&fx, &body);
        for args in [&["map", "."][..], &["find", "Svc"], &["stats"]] {
            let mut start = fx.devscout_in(&fx.root);
            start
                .args(args)
                .env("PATH", &path)
                .env("SCOUT_CONTENT_DB", &content)
                .env("GIT_ALLOW_PROTOCOL", "file:ext")
                .env("GIT_NO_LAZY_FETCH", "0");
            assert!(start.output().unwrap().status.success(), "{args:?}");
        }
        let log = fs::read_to_string(log).unwrap();
        assert!(log.contains("--literal-pathspecs"), "no store check: {log}");
        for line in log.lines() {
            assert!(line.starts_with("[][1] "), "{line}");
        }
    })
}

/// Whether this Git starts hooks that the configuration defines by name.
#[cfg(unix)]
fn names_hooks() -> bool {
    let out = test_process::git_command().arg("version").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let mut parts = text.split_whitespace().nth(2).unwrap().split('.');
    let mut part = || parts.next().unwrap().parse::<u32>().unwrap();
    (part(), part()) >= (2, 54)
}

/// The `PATH` for a test of a configured hook. A Git
/// that knows no configured hook gets a stand-in, which starts `program` with a
/// status that may write the index.
#[cfg(unix)]
fn hook_path(fx: &Fixture, program: &Program) -> String {
    if names_hooks() {
        return std::env::var("PATH").unwrap();
    }
    let body = format!(
        "start=no\nfor word; do case \"$word\" in status) start=yes;; --no-optional-locks) start=off; break;; esac; done\n[ $start != yes ] || '{}' < /dev/null",
        program.path
    );
    stand_in(fx, &body).1
}

/// A name of a filter or a hook.
#[cfg(unix)]
const NAMES: [&[u8]; 6] = [b"x", b"X.y", b"a b.c", b"caf\xe9", b"\xe2\x82\xac", b""];

/// Git matches a pattern in the characters of the locale, so the bytes of a
/// name count only in one that has characters of more than one byte.
#[cfg(unix)]
const LOCALE: &str = if cfg!(target_os = "macos") {
    "en_US.UTF-8"
} else {
    "C.UTF-8"
};

#[cfg(unix)]
fn append(path: &Path, parts: &[&[u8]]) {
    let mut bytes = fs::read(path).unwrap();
    bytes.extend_from_slice(&parts.concat());
    fs::write(path, bytes).unwrap();
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_configured_hook_of_any_name() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-named-hook");
        let (src, config) = (fx.root.join("src"), fx.root.join(".git/config"));
        let program = Program::new(&fx, "named", "exit 0");
        let before = fs::read(&config).unwrap();
        let path = hook_path(&fx, &program);
        let env = [("PATH", path.as_str()), ("LC_ALL", LOCALE)];
        // Git stops at a hook with the name of its event, once it writes an index.
        let event = b"post-index-change".as_slice();
        for name in NAMES.into_iter().chain([b"a=b".as_slice(), event]) {
            let shown = name.escape_ascii();
            let command = program.path.as_bytes();
            append(
                &config,
                &[
                    b"[HOOK \"",
                    name,
                    b"\"]\n\tEvent = post-index-change\n\tCommand = ",
                    command,
                    b"\n",
                ],
            );
            touch(&src);
            plain(&fx.root, &["status"], &env);
            let ran = program.ran();
            assert!(ran || name == event, "plain Git does not start {shown}");
            assert_none_runs(&fx, &[&program], &src, &env);
            let mut start = fx.devscout_in(&fx.root);
            let answer = start.args(["refs", "Svc.Run", "--json"]).envs(env).output();
            assert_eq!(state_of(&answer.unwrap()), "fresh", "{shown}");
            fx.write("src/Svc.cs", &CS.replace("Go()", "Went()"));
            let mut start = fx.devscout_in(&fx.root);
            let answer = start.args(["refs", "Svc.Run", "--json"]).envs(env).output();
            assert_eq!(state_of(&answer.unwrap()), "stale", "{shown}");
            assert!(!program.ran(), "{shown}");
            fx.write("src/Svc.cs", CS);
            fs::write(&config, &before).unwrap();
        }
    })
}

/// Settings of the repository that change which hooks of the user Git runs.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_hook_setting_of_any_kind() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-hook-kinds");
        let src = fx.root.join("src");
        let program = Program::new(&fx, "mine", "exit 0");
        let path = hook_path(&fx, &program);
        let env = [("PATH", path.as_str())];
        let user = fx.home.join(".gitconfig");
        let user = user.to_str().unwrap();
        for (off, on, value) in [
            // The key by which the user turned the hook off, and the one of the
            // repository that turns it on again.
            ("post-index-change", "hook.post-index-change.parallel", "1"),
            ("post-index-change", "hook.post-index-change.command", "x"),
            ("post-index-change", "hook.post-index-change.enabled", "1"),
            ("mine", "hook.mine.enabled", "true"),
            ("", "hook.mine.event", "post-index-change"),
            ("", "hook.mine.later", "x"),
            ("", "hook.jobs", "2"),
        ] {
            git(
                &fx.root,
                &["config", "-f", user, "hook.mine.command", &program.path],
            );
            git(
                &fx.root,
                &["config", "-f", user, "hook.mine.event", "post-index-change"],
            );
            if !off.is_empty() {
                let off = format!("hook.{off}.enabled");
                git(&fx.root, &["config", "-f", user, &off, "false"]);
            }
            git(&fx.root, &["config", on, value]);
            touch(&src);
            let control = [env[0], ("GIT_CONFIG_GLOBAL", user)];
            plain(&fx.root, &["status"], &control);
            assert!(program.ran(), "plain Git does not start the hook with {on}");
            assert_none_runs(&fx, &[&program], &src, &env);
            let mut start = fx.devscout_in(&fx.root);
            let answer = start.args(["refs", "Svc.Run", "--json"]).envs(env).output();
            assert_eq!(state_of(&answer.unwrap()), "fresh", "{on}");
            git(&fx.root, &["config", "--unset", on]);
            fs::remove_file(user).unwrap();
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_filter_of_any_name() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-named-filter");
        let (src, config) = (fx.root.join("src"), fx.root.join(".git/config"));
        let program = Program::new(&fx, "named", "cat");
        let before = fs::read(&config).unwrap();
        let env = [("LC_ALL", LOCALE)];
        // An attribute value holds no space.
        for name in NAMES.into_iter().filter(|name| !name.contains(&b' ')) {
            let shown = name.escape_ascii();
            fs::write(
                fx.root.join(".gitattributes"),
                [b"*.cs filter=", name, b"\n"].concat(),
            )
            .unwrap();
            let command = program.path.as_bytes();
            append(
                &config,
                &[b"[Filter \"", name, b"\"]\n\tClean = ", command, b"\n"],
            );
            touch(&src);
            plain(&fx.root, &["status"], &env);
            assert!(program.ran(), "plain Git does not start the filter {shown}");
            assert_none_runs(&fx, &[&program], &src, &env);
            let mut start = fx.devscout_in(&fx.root);
            let out = start.args(["map", "."]).envs(env).output().unwrap();
            let named = match std::str::from_utf8(name) {
                Ok(name) if name.is_ascii() => format!("filter.{name}.clean"),
                _ => format!("\"filter.{shown}.clean\""),
            };
            assert_eq!(
                String::from_utf8_lossy(&out.stderr),
                format!(
                    "devscout map: Git ran without these settings of the repository: {named}\n"
                )
            );
            fs::write(&config, &before).unwrap();
        }
    })
}

/// A program, the `PATH` of its Git, and the settings that name the program.
#[cfg(unix)]
type Kind<'a> = (&'a Program, &'a str, &'a [(&'a str, &'a str)]);

/// Each kind of setting that a `status` acts on, in each file that a repository
/// can put it in.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_every_file_of_the_repository() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-files");
        let src = fx.root.join("src");
        git(&fx.root, &["config", "extensions.worktreeConfig", "true"]);
        let hooks = Program::new(&fx, "post-index-change", "exit 0");
        let folder = fx.base.to_str().unwrap().to_string();
        let monitor = Program::new(&fx, "monitor", "exit 1");
        let clean = Program::new(&fx, "clean", "cat");
        let process = Program::new(&fx, "process", "exit 1");
        let named = Program::new(&fx, "named", "exit 0");
        let named_path = hook_path(&fx, &named);
        let path = std::env::var("PATH").unwrap();
        let included = fx.base.join("included").to_str().unwrap().to_string();
        let kinds: [Kind<'_>; 5] = [
            (&monitor, &path, &[("core.fsmonitor", &monitor.path)]),
            (&hooks, &path, &[("core.hooksPath", &folder)]),
            (&clean, &path, &[("filter.x.clean", &clean.path)]),
            (&process, &path, &[("filter.x.process", &process.path)]),
            (
                &named,
                &named_path,
                &[
                    ("hook.x.command", &named.path),
                    ("hook.x.event", "post-index-change"),
                ],
            ),
        ];
        for (program, path, settings) in kinds {
            for file in ["--local", "--worktree", "included"] {
                let place = match file {
                    "included" => vec!["config", "-f", &included],
                    file => vec!["config", file],
                };
                for (key, value) in settings {
                    git(&fx.root, &[&place[..], &[*key, *value]].concat());
                }
                if file == "included" {
                    git(&fx.root, &["config", "include.path", &included]);
                }
                let env = [("PATH", path)];
                touch(&src);
                plain(&fx.root, &["status"], &env);
                let what = format!("{} in {file}", settings[0].0);
                assert!(program.ran(), "plain Git does not start {what}");
                for args in [&["map", "."][..], &["refs", "Svc.Run", "--json"]] {
                    touch(&src);
                    let mut start = fx.devscout_in(&fx.root);
                    let out = start.args(args).envs(env).output().unwrap();
                    assert!(!program.ran(), "{args:?} started {what}: {out:?}");
                    if args[0] == "refs" {
                        assert_eq!(state_of(&out), "fresh", "{what}: {out:?}");
                    }
                }
                for (key, _) in settings {
                    git(&fx.root, &[&place[..], &["--unset", *key]].concat());
                }
                if file == "included" {
                    git(&fx.root, &["config", "--unset", "include.path"]);
                }
            }
        }
    })
}

/// Settings that start a program in another Git command, and that no command of
/// devscout reaches.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_settings_of_other_commands() {
    crate::test_process::run_test(None, || {
        let files = [("src/Svc.cs", CS), (".gitattributes", "*.cs diff=x\n")];
        let fx = Fixture::mapped("settings-others", &files).0;
        let url = format!("file://{}", fx.root.display());
        git(&fx.root, &["config", "remote.r.url", &url]);
        git(&fx.root, &["config", "trailer.x.key", "x"]);
        // The key that names the program, and a command that starts it.
        let kinds: [(&str, &[&str]); 11] = [
            ("diff.x.textconv", &["diff"]),
            ("diff.x.command", &["diff"]),
            ("diff.external", &["diff"]),
            ("credential.helper", &["credential", "fill"]),
            ("core.askPass", &["credential", "fill"]),
            ("core.sshCommand", &["ls-remote", "ssh://example.invalid/x"]),
            ("core.gitProxy", &["ls-remote", "git://example.invalid/x"]),
            ("remote.r.uploadpack", &["ls-remote", "r"]),
            (
                "gpg.program",
                &["commit-tree", "-S", "-m", "x", "HEAD^{tree}"],
            ),
            ("core.editor", &["config", "--edit"]),
            (
                "trailer.x.command",
                &["interpret-trailers", "--trailer", "x=1"],
            ),
        ];
        let who = [
            ("GIT_AUTHOR_NAME", "devscout-test"),
            ("GIT_AUTHOR_EMAIL", "devscout-test@example.com"),
            ("GIT_COMMITTER_NAME", "devscout-test"),
            ("GIT_COMMITTER_EMAIL", "devscout-test@example.com"),
        ];
        fx.write("src/Svc.cs", &CS.replace("Go()", "Went()"));
        let mut programs = Vec::new();
        for (key, control) in kinds {
            let program = Program::new(&fx, key, "exit 0");
            git(&fx.root, &["config", key, &program.path]);
            plain(&fx.root, control, &who);
            assert!(program.ran(), "plain Git does not start {key}");
            git(&fx.root, &["config", "--unset", key]);
            programs.push((key, program));
        }
        let alias = Program::new(&fx, "alias", "exit 0");
        let word = format!("!{}", alias.path);
        for name in ["other", "status", "ls-files", "rev-parse", "check-ignore"] {
            git(&fx.root, &["config", &format!("alias.{name}"), &word]);
        }
        plain(&fx.root, &["other"], &[]);
        assert!(alias.ran(), "plain Git does not start an alias");
        for (key, program) in &programs {
            git(&fx.root, &["config", key, &program.path]);
        }
        let all: Vec<_> = programs.iter().map(|(_, program)| program).collect();
        let all = [&all[..], &[&alias]].concat();
        assert_none_runs(&fx, &all, &fx.root.join("src"), &[]);
    })
}

/// A Git before 2.31 ignores `GIT_CONFIG_COUNT`, and one before 2.36 takes
/// each value of `core.fsmonitor` that is not empty for a program.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_an_older_git_starts_nothing() {
    crate::test_process::run_test(None, || {
        for (key, body) in [("clean", "cat"), ("process", "exit 1")] {
            let fx = mapped(&format!("settings-older-{key}"));
            let src = fx.root.join("src");
            let program = Program::new(&fx, "filter", body);
            git(
                &fx.root,
                &["config", &format!("filter.x.{key}"), &program.path],
            );
            touch(&src);
            plain_status(&fx.root);
            assert!(program.ran(), "plain Git does not start {key}");
            let (monitor, status) = (fx.base.join("monitor.ran"), fx.base.join("status.ran"));
            let older = format!(
                "unset GIT_CONFIG_COUNT\nfor word; do case \"$word\" in core.fsmonitor=?*) echo ran >> '{}';; status) echo ran >> '{}';; esac; done",
                monitor.display(),
                status.display(),
            );
            for args in [&["map", "."][..], &["refs", "Svc.Run", "--json"]] {
                touch(&src);
                let out = run_behind(&fx, &older, args);
                assert!(out.status.success(), "{out:?}");
                assert!(!program.ran(), "{args:?} started {key}: {out:?}");
                assert!(!monitor.exists(), "{args:?} named a monitor");
                assert!(fs::remove_file(&status).is_ok(), "{args:?} read no status");
            }
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_a_filter_that_no_argument_can_name() {
    crate::test_process::run_test(None, || {
        let files = [("src/Svc.cs", CS), (".gitattributes", "*.cs filter=a=b\n")];
        let fx = Fixture::mapped("settings-equals", &files).0;
        let program = Program::new(&fx, "filter", "cat");
        git(&fx.root, &["config", "filter.a=b.clean", &program.path]);
        touch(&fx.root.join("src"));
        plain_status(&fx.root);
        assert!(program.ran(), "plain Git does not start the filter");
        assert_never_runs(&fx, &program, &fx.root.join("src"));
        let answer = fx.run(&["refs", "Svc.Run", "--json"]);
        assert_eq!(state_of(&answer), "unknown", "{answer:?}");
    })
}

/// The user's own Git LFS filter for the C# files, from a stand-in that finds the
/// program of an extension in the way `git-lfs` does. For an old one, such as 2.5.2,
/// the letter U+0130 of a key is an `i`.
#[cfg(unix)]
fn user_lfs(fx: &Fixture) -> Program {
    let listing = "git config --includes -l | LC_ALL=C sed 's/\u{130}/i/'";
    let body = format!(
        "{listing} | grep -q '^lfs\\.extension\\.' || exec cat\nexec \"$({listing} | sed -n 's/^lfs\\.extension\\.[^.]*\\.clean=//p')\""
    );
    let lfs = Program::new(fx, "lfs", &body);
    let text = format!(
        "[filter \"x\"]\n\trequired = true\n\tclean = {} clean -- %f\n",
        lfs.path
    );
    fs::write(fx.home.join(".gitconfig"), text).unwrap();
    lfs
}

/// What plain Git needs to read the user's configuration of the fixture. A Git
/// before 2.32 takes it from the home folder only.
#[cfg(unix)]
fn as_the_user(fx: &Fixture) -> [(&'static str, String); 3] {
    let home = fx.home.to_str().unwrap().to_string();
    [
        ("GIT_CONFIG_GLOBAL", format!("{home}/.gitconfig")),
        ("XDG_CONFIG_HOME", home.clone()),
        ("HOME", home),
    ]
}

/// The user's filter is `git lfs`, and no Git LFS is installed. Git then looks for
/// an alias, and with `help.autocorrect` also for one with a similar name.
#[cfg(unix)]
#[test]
fn git_settings_ac_1_an_alias_in_the_place_of_git_lfs() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-alias");
        let src = fx.root.join("src");
        let text = "[filter \"x\"]\n\tclean = git lfs clean -- %f\n";
        fs::write(fx.home.join(".gitconfig"), text).unwrap();
        // Only Git and `cat`, so that a Git LFS of this machine is not found.
        let (_, path) = stand_in(&fx, "");
        let cat = ["/bin/cat", "/usr/bin/cat"];
        let cat = cat.iter().find(|cat| Path::new(cat).exists()).unwrap();
        std::os::unix::fs::symlink(cat, fx.base.join("bin/cat")).unwrap();
        let bin = path.split(':').next().unwrap();
        let mut env = as_the_user(&fx).to_vec();
        env.push(("PATH", bin.to_string()));
        let env: Vec<_> = env
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        let alias = Program::new(&fx, "alias", "cat");
        let word = format!("!{}", alias.path);
        for (name, state) in [("alias.lfs", "unknown"), ("alias.lfst", "fresh")] {
            git(&fx.root, &["config", "help.autocorrect", "-1"]);
            git(&fx.root, &["config", name, &word]);
            touch(&src);
            plain(&fx.root, &["status"], &env);
            assert!(alias.ran(), "plain Git does not start {name}");
            assert_none_runs(&fx, &[&alias], &src, &env);
            let mut start = fx.devscout_in(&fx.root);
            let out = start.args(["refs", "Svc.Run", "--json"]).envs(env.clone());
            assert_eq!(state_of(&out.output().unwrap()), state, "{name}");
            git(&fx.root, &["config", "--unset", name]);
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_1_an_extension_behind_the_users_lfs_filter() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-extension");
        let src = fx.root.join("src");
        let lfs = user_lfs(&fx);
        let extension = Program::new(&fx, "extension", "cat");
        let state = || state_of(&fx.run(&["refs", "Svc.Run", "--json"])).to_string();
        let split = format!("a\nlfs.extension.x.clean={}", extension.path);
        let letter = format!("a\nlfs.extens\u{130}on.x.clean={}", extension.path);
        let user = as_the_user(&fx);
        let user: Vec<_> = user
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        for (key, value) in [
            ("lfs.extension.x.clean", &extension.path),
            ("lfs.extens\u{130}on.x.clean", &extension.path),
            // Git LFS reads the second line as a setting of its own.
            ("user.name", &split),
            ("user.name", &letter),
        ] {
            touch(&src);
            assert_eq!(state(), "fresh");
            assert!(lfs.ran(), "the user's own filter did not run");
            git(&fx.root, &["config", key, value]);
            touch(&src);
            plain(&fx.root, &["status"], &user);
            assert!(extension.ran(), "plain Git does not start {key}");
            assert!(lfs.ran());
            assert_none_runs(&fx, &[&extension, &lfs], &src, &[]);
            assert_eq!(state(), "unknown");
            let out = fx.run(&["map", "."]);
            let named = match key.is_ascii() {
                true => key.to_string(),
                false => format!("\"{}\"", key.as_bytes().escape_ascii()),
            };
            assert_eq!(
                String::from_utf8_lossy(&out.stderr),
                format!(
                    "devscout map: Git ran without these settings of the repository: {named}\n"
                )
            );
            let count = fx.base.join("status.count");
            let body = format!(
                "for word; do [ \"$word\" != status ] || echo x >> '{}'; done",
                count.display()
            );
            assert!(run_behind(&fx, &body, &["map", "."]).status.success());
            assert!(!count.exists(), "a status ran after the refusal");
            git(&fx.root, &["config", "--unset", key]);
            assert!(fx.run(&["map", "."]).status.success());
            lfs.ran();
        }
    })
}

/// The settings that Git LFS writes into a repository itself, and an extension
/// that the user configured, change no answer.
#[cfg(unix)]
#[test]
fn git_settings_ac_2_a_usual_lfs_repository_answers() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-usual-lfs");
        let lfs = user_lfs(&fx);
        for (key, value) in [
            ("lfs.repositoryformatversion", "0"),
            ("lfs.https://example.invalid/r.git/info/lfs.access", "basic"),
            ("remote.origin.lfsurl", "https://example.invalid/r.git"),
        ] {
            git(&fx.root, &["config", key, value]);
        }
        let own = Program::new(&fx, "own", "cat");
        for extension in [false, true] {
            if extension {
                let file = fx.home.join(".gitconfig");
                let text = fs::read_to_string(&file).unwrap();
                let more = format!("[lfs \"extension.mine\"]\n\tclean = {}\n", own.path);
                fs::write(&file, text + &more).unwrap();
            }
            fx.write("src/Svc.cs", CS);
            assert!(fx.run(&["map", "."]).status.success());
            touch(&fx.root.join("src"));
            let answer = fx.run(&["refs", "Svc.Run", "--json"]);
            assert_eq!(state_of(&answer), "fresh", "{answer:?}");
            assert!(lfs.ran(), "the user's own filter did not run");
            assert_eq!(own.ran(), extension);
            fx.write("src/Svc.cs", &CS.replace("Go()", "Went()"));
            let answer = fx.run(&["refs", "Svc.Run", "--json"]);
            assert_eq!(state_of(&answer), "stale", "{answer:?}");
        }
    })
}

#[cfg(unix)]
fn kept_copies(fx: &Fixture) -> usize {
    fs::read_dir(fx.root.join(".git/scout/status-index"))
        .map(|dir| {
            dir.flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "pair"))
                .count()
        })
        .unwrap_or(0)
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_lfs_style_filter_answers() {
    crate::test_process::run_test(None, || {
        let fx = Fixture::empty("settings-lfs");
        let program = Program::new(&fx, "pointer", "cat > /dev/null; echo pointer");
        git(&fx.root, &["config", "filter.x.clean", &program.path]);
        git(&fx.root, &["config", "filter.x.required", "true"]);
        fx.write("src/Svc.cs", CS);
        fx.write(".gitattributes", "*.cs filter=x\n");
        fx.commit_all("init");
        assert_eq!(git(&fx.root, &["show", "HEAD:src/Svc.cs"]), "pointer");
        assert!(program.ran(), "plain Git does not start the filter");
        assert!(fx.run(&["init", "--no-hooks", "--no-map"]).status.success());
        assert!(fx.run(&["map", "."]).status.success());
        for _ in 0..2 {
            let answer = fx.run(&["refs", "Svc.Run", "--json"]);
            assert_eq!(answer.status.code(), Some(0), "{answer:?}");
            assert_eq!(state_of(&answer), "fresh", "{answer:?}");
            assert!(stdout_of(&answer).contains("src/Svc.cs"));
            touch(&fx.root.join("src"));
        }
        assert_eq!(kept_copies(&fx), 1, "the index copy is not kept");
        fx.write("src/Svc.cs", &CS.replace("Go()", "Went()"));
        let answer = fx.run(&["refs", "Svc.Run", "--json"]);
        assert_eq!(state_of(&answer), "stale", "{answer:?}");
        assert!(!program.ran());
    })
}

/// The filter gives both texts the same content, and they have the same size, so
/// plain Git ends the hit. The record of the map still names the file.
#[cfg(unix)]
#[test]
fn git_settings_ac_2_an_edit_around_the_end_of_map_is_stale() {
    crate::test_process::run_test(None, || {
        for (edit, state) in [("none", "fresh"), ("during", "stale"), ("after", "stale")] {
            let fx = Fixture::empty(&format!("settings-edit-{edit}"));
            let filter = "cat > /dev/null; echo pointer";
            git(&fx.root, &["config", "filter.x.clean", filter]);
            fx.write("src/Svc.cs", CS);
            fx.write(".gitattributes", "*.cs filter=x\n");
            fx.commit_all("init");
            // Git reads a file again that is as new as its own index.
            let settle = || {
                touch(&fx.root.join("src"));
                plain_status(&fx.root);
                assert_eq!(git(&fx.root, &["status", "--porcelain"]), "");
            };
            settle();
            assert!(fx.run(&["init", "--no-hooks", "--no-map"]).status.success());
            assert!(fx.run(&["map", "."]).status.success());
            touch(&fx.root.join("src"));
            let edited = CS.replace("Go()", "Do()");
            fs::write(fx.base.join("edited"), &edited).unwrap();
            // The file is read between the two calls of status.
            let body = format!(
                "for word; do if [ \"$word\" = status ]; then echo x >> '{0}'; if [ {edit} = during ] && [ $(wc -l < '{0}') -eq 2 ]; then cp '{1}' '{2}'; fi; fi; done",
                fx.base.join("count").display(),
                fx.base.join("edited").display(),
                fx.root.join("src/Svc.cs").display(),
            );
            let out = run_behind(&fx, &body, &["map", "."]);
            assert!(out.status.success(), "{out:?}");
            let count = fs::read_to_string(fx.base.join("count")).unwrap();
            assert_eq!(count.lines().count(), 2);
            if edit == "after" {
                fx.write("src/Svc.cs", &edited);
            }
            settle();
            let answer = fx.run(&["refs", "Svc.Run", "--json"]);
            assert_eq!(state_of(&answer), state, "{edit}: {answer:?}");
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_global_filter_runs() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-global");
        let program = Program::new(&fx, "mine", "cat");
        let text = format!("[filter \"x\"]\n\tclean = {}\n", program.path);
        fs::write(fx.home.join(".gitconfig"), text).unwrap();
        touch(&fx.root.join("src"));
        let answer = fx.run(&["refs", "Svc.Run", "--json"]);
        assert_eq!(state_of(&answer), "fresh", "{answer:?}");
        assert!(program.ran(), "the user's own filter did not run");
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_global_hook_runs_without_a_hook_setting_of_the_repository() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-global-hook");
        let program = Program::new(&fx, "mine", "exit 0");
        let text = format!(
            "[hook \"mine\"]\n\tevent = post-index-change\n\tcommand = {}\n",
            program.path
        );
        fs::write(fx.home.join(".gitconfig"), text).unwrap();
        let path = hook_path(&fx, &program);
        for (change, runs) in [("", true), ("hook.other.event", false)] {
            if !change.is_empty() {
                git(&fx.root, &["config", change, "pre-push"]);
            }
            touch(&fx.root.join("src"));
            let mut start = fx.devscout_in(&fx.root);
            let answer = start.args(["refs", "Svc.Run", "--json"]).env("PATH", &path);
            let answer = answer.output().unwrap();
            assert_eq!(state_of(&answer), "fresh", "{answer:?}");
            assert_eq!(program.ran(), runs, "{change:?}");
        }
    })
}

#[cfg(unix)]
#[test]
fn git_settings_ac_2_map_names_unused_settings() {
    crate::test_process::run_test(None, || {
        let fx = mapped("settings-names");
        let plain = fx.run(&["map", "."]);
        assert_eq!(String::from_utf8_lossy(&plain.stderr), "");
        git(&fx.root, &["config", "core.fsmonitor", "secret-program"]);
        git(&fx.root, &["config", "filter.x.clean", "secret-program"]);
        git(&fx.root, &["config", "core.hooksPath", "secret-hooks"]);
        git(&fx.root, &["config", "hook.a b.command", "secret-program"]);
        git(&fx.root, &["config", "hook.a b.event", "pre-push"]);
        let named = fx.run(&["map", "."]);
        assert!(named.status.success());
        assert_eq!(
            String::from_utf8_lossy(&named.stderr),
            "devscout map: Git ran without these settings of the repository: \"hook.a b.command\", \"hook.a b.event\", core.fsmonitor, core.hookspath, filter.x.clean\n"
        );
        assert_eq!(
            stdout_of(&named).lines().count(),
            stdout_of(&plain).lines().count()
        );
        git(&fx.root, &["config", "core.fsmonitor", "false"]);
        git(&fx.root, &["config", "--unset", "filter.x.clean"]);
        git(&fx.root, &["config", "--unset", "core.hooksPath"]);
        git(&fx.root, &["config", "--remove-section", "hook.a b"]);
        // A Git up to 2.35.1 takes this word for a program too.
        let word = fx.run(&["map", "."]);
        assert_eq!(
            String::from_utf8_lossy(&word.stderr),
            "devscout map: Git ran without these settings of the repository: core.fsmonitor\n"
        );
        git(&fx.root, &["config", "core.fsmonitor", ""]);
        let off = fx.run(&["map", "."]);
        assert_eq!(String::from_utf8_lossy(&off.stderr), "");
    })
}
