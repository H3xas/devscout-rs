//! The shared rule that claims each test fixture directory, and the scan that
//! keeps every read of the system temporary folder inside that rule.

#[path = "fixture_dir_claim/owner_scan.rs"]
mod owner_scan;
mod test_process;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use test_process::{claim_dir, fresh_dir, git_command};

fn unique_label(test: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after the epoch")
        .as_nanos();
    format!("devscout-{test}-{}-{stamp}", std::process::id())
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = git_command()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must run");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git output is utf-8")
        .trim()
        .to_string()
}

fn commit_repo(dir: &Path) -> String {
    run_git(dir, &["init", "-q"]);
    run_git(dir, &["config", "user.email", "fixture@example.invalid"]);
    run_git(dir, &["config", "user.name", "fixture"]);
    fs::write(dir.join("planted.txt"), "earlier run\n").expect("write the planted file");
    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-q", "-m", "planted"]);
    run_git(dir, &["rev-parse", "HEAD"])
}

fn assert_new_empty_dir(path: &Path) {
    let metadata = fs::symlink_metadata(path).expect("the claimed path exists");
    assert!(
        metadata.file_type().is_dir(),
        "{} is not a directory",
        path.display()
    );
    assert_eq!(
        fs::read_dir(path)
            .expect("read a claimed directory")
            .count(),
        0,
        "{} is not empty",
        path.display()
    );
}

fn variant(wanted: &Path, attempt: u32) -> PathBuf {
    if attempt == 0 {
        wanted.to_path_buf()
    } else {
        wanted.with_file_name(format!(
            "{}-{attempt}",
            wanted.file_name().expect("a wanted name").to_string_lossy()
        ))
    }
}

#[test]
fn fixture_dir_claim_ac_1_a_taken_directory_that_holds_a_repository_is_kept() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir(&unique_label("claim-repo"));
        let wanted = parent.join("taken-repo");
        fs::create_dir(&wanted).expect("create the taken directory");
        let head = commit_repo(&wanted);

        let first = claim_dir(wanted.clone());
        let second = claim_dir(wanted.clone());
        assert_eq!(first, variant(&wanted, 1));
        assert_eq!(second, variant(&wanted, 2));
        assert_new_empty_dir(&first);
        assert_new_empty_dir(&second);

        assert_eq!(
            run_git(&wanted, &["rev-parse", "HEAD"]),
            head,
            "the taken repository lost its head"
        );
        assert_eq!(
            run_git(&wanted, &["status", "--porcelain"]),
            "",
            "the taken repository is not clean"
        );
    })
}

#[test]
fn fixture_dir_claim_ac_1_a_taken_regular_file_is_kept() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir(&unique_label("claim-file"));
        let wanted = parent.join("taken-file");
        fs::write(&wanted, "earlier run\n").expect("write the taken file");

        let first = claim_dir(wanted.clone());
        let second = claim_dir(wanted.clone());
        assert_eq!(first, variant(&wanted, 1));
        assert_eq!(second, variant(&wanted, 2));
        assert_new_empty_dir(&first);
        assert_new_empty_dir(&second);
        assert_eq!(
            fs::read(&wanted).expect("read the taken file"),
            b"earlier run\n",
            "the taken file changed"
        );
    })
}

#[cfg(unix)]
#[test]
fn fixture_dir_claim_ac_1_a_taken_link_to_a_directory_keeps_its_target() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir(&unique_label("claim-link"));
        let target = parent.join("target");
        fs::create_dir(&target).expect("create the link target");
        fs::write(target.join("planted.txt"), "earlier run\n").expect("write the target file");
        let wanted = parent.join("taken-link");
        std::os::unix::fs::symlink(&target, &wanted).expect("create the taken link");

        let first = claim_dir(wanted.clone());
        let second = claim_dir(wanted.clone());
        assert_eq!(first, variant(&wanted, 1));
        assert_eq!(second, variant(&wanted, 2));
        assert_new_empty_dir(&first);
        assert_new_empty_dir(&second);

        assert_eq!(
            fs::read_link(&wanted).expect("read the taken link"),
            target,
            "the taken link changed its target"
        );
        assert_eq!(
            fs::read(target.join("planted.txt")).expect("read the target file"),
            b"earlier run\n",
            "the link target changed"
        );
    })
}

#[test]
fn fixture_dir_claim_ac_1_parallel_claims_of_one_name_get_distinct_directories() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir(&unique_label("claim-race"));
        let wanted = parent.join("shared");
        let context = test_process::TestScope::current();
        let claims: Vec<test_process::TestPath> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| context.attach(|| claim_dir(wanted.clone()))))
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().expect("a claim thread"))
                .collect()
        });

        let names: BTreeSet<String> = claims
            .iter()
            .map(|claim| {
                claim
                    .file_name()
                    .expect("a claimed name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(claims.len(), 8, "a claim is missing");
        assert_eq!(names.len(), 8, "two claims share one directory");
        for claim in &claims {
            assert_new_empty_dir(claim);
        }
    })
}

#[test]
fn fixture_dir_claim_ac_2_the_integration_seam_skips_a_taken_base_name() {
    crate::test_process::run_test(None, || {
        let parent = fresh_dir("integration-claims");
        let first = parent.as_path().join("taken");
        fs::create_dir(&first).expect("create the taken directory");
        let head = commit_repo(&first);

        let claimed = claim_dir(&first);
        let expected = first.with_file_name(format!(
            "{}-1",
            first.file_name().expect("a base name").to_string_lossy()
        ));
        assert_eq!(claimed, expected, "the taken base name is not skipped");
        assert_new_empty_dir(&claimed);
        assert_eq!(
            run_git(&first, &["rev-parse", "HEAD"]),
            head,
            "the planted repository lost its head"
        );
        assert_eq!(
            run_git(&first, &["status", "--porcelain"]),
            "",
            "the planted repository is not clean"
        );
    })
}

const SCAN_ALLOWED: [&str; 1] = ["src/test_process/inputs.rs"];
const SCAN_HELPER: &str = "src/test_process/inputs.rs";

fn temporary_name() -> String {
    ["temp", "dir"].join("_")
}

fn env_module() -> String {
    ["std", "env"].join("::")
}

fn tmpdir_name() -> String {
    ["TMP", "DIR"].concat()
}

fn helper_source() -> String {
    format!(
        "fn f() {{\n    let _ = {}::{}();\n}}\n",
        env_module(),
        temporary_name()
    )
}

fn temp_reads(text: &str) -> Vec<(usize, String)> {
    let needle = temporary_name();
    let mut found = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = text[cursor..].find(&needle) {
        let at = cursor + offset;
        cursor = at + needle.len();
        if let Some(after) = text[cursor..].chars().next() {
            if after.is_alphanumeric() || after == '_' {
                continue;
            }
        }
        if at > 0 {
            let before = text[..at]
                .chars()
                .next_back()
                .expect("a preceding character");
            if before.is_alphanumeric() || before == '_' {
                continue;
            }
        }
        let prefix = text[..at].trim_end_matches(|character: char| character.is_whitespace());
        let Some(before_colons) = prefix.strip_suffix("::") else {
            continue;
        };
        let module = before_colons.trim_end_matches(|character: char| character.is_whitespace());
        let start = module
            .rfind(|character: char| !(character.is_alphanumeric() || character == '_'))
            .map(|index| index + 1)
            .unwrap_or(0);
        if &module[start..] != "env" {
            continue;
        }
        let line = text[..start].matches('\n').count() + 1;
        found.push((line, format!("{}::{}", &module[start..], needle)));
    }
    found
}

fn import_forms(text: &str) -> Vec<(usize, String)> {
    let needle = temporary_name();
    let alias_self = format!("env::{{self{}", "as");
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("use ") {
            continue;
        }
        let compact: String = trimmed
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        if compact.contains(&alias_self) || compact.contains("std::envas") {
            found.push((
                index + 1,
                "an aliased import of the environment module".to_string(),
            ));
            continue;
        }
        if compact.contains("std::env::*") {
            found.push((
                index + 1,
                "a glob import of the environment module".to_string(),
            ));
            continue;
        }
        if let Some(at) = compact.find(&needle) {
            if compact[..at].contains("env") {
                found.push((index + 1, format!("an import of {needle}")));
            }
        }
    }
    found
}

fn tmpdir_literals(text: &str) -> Vec<(usize, String)> {
    let needle = format!("\"{}\"", tmpdir_name());
    let mut found = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = text[cursor..].find(&needle) {
        let at = cursor + offset;
        cursor = at + needle.len();
        let prefix = text[..at].trim_end_matches(|character: char| character.is_whitespace());
        let allowed = prefix
            .strip_suffix('(')
            .map(|call| {
                let receiver = call.trim_end_matches(|character: char| character.is_whitespace());
                receiver.ends_with(".env") || receiver.ends_with(".env_remove")
            })
            .unwrap_or(false);
        if !allowed {
            let line = text[..at].matches('\n').count() + 1;
            found.push((line, needle.clone()));
        }
    }
    found
}

fn scan_sources(sources: &[(String, Vec<u8>)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut helper_reads = 0usize;
    for (file, bytes) in sources {
        let Ok(text) = std::str::from_utf8(bytes) else {
            problems.push(format!("{file}: source is not UTF-8"));
            continue;
        };
        let reads = temp_reads(text);
        if file == SCAN_HELPER {
            helper_reads += reads.len();
        }
        if SCAN_ALLOWED.contains(&file.as_str()) {
            continue;
        }
        let read_lines: BTreeSet<usize> = reads.iter().map(|(line, _)| *line).collect();
        for (line, expression) in reads {
            problems.push(format!(
                "{file}:{line}: `{expression}` reads the system temporary folder; use test_process::fresh_dir"
            ));
        }
        for (line, expression) in import_forms(text) {
            if read_lines.contains(&line) {
                continue;
            }
            problems.push(format!(
                "{file}:{line}: `{expression}` hides a read of the system temporary folder; use test_process::fresh_dir"
            ));
        }
        for (line, expression) in tmpdir_literals(text) {
            problems.push(format!(
                "{file}:{line}: `{expression}` reads the temporary folder name; use test_process::fresh_dir"
            ));
        }
    }
    if helper_reads == 0 {
        problems.push(format!(
            "{SCAN_HELPER}: holds no read of the system temporary folder"
        ));
    }
    problems
}

fn scan_one(source: &str) -> Vec<String> {
    let sources = [
        (SCAN_HELPER.to_string(), helper_source().into_bytes()),
        ("src/example.rs".to_string(), source.as_bytes().to_vec()),
    ];
    scan_sources(&sources)
}

fn tree_sources() -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    for directory in ["src", "tests"] {
        collect_sources(&root.join(directory), root, &mut sources);
    }
    sources.sort_by(|left, right| left.0.cmp(&right.0));
    sources
}

fn collect_sources(directory: &Path, root: &Path, sources: &mut Vec<(String, Vec<u8>)>) {
    let entries = fs::read_dir(directory).expect("read source directory");
    for entry in entries {
        let entry = entry.expect("source entry");
        let path = entry.path();
        let file_type = entry.file_type().expect("source entry type");
        if file_type.is_dir() {
            collect_sources(&path, root, sources);
        } else if path.extension() == Some(OsStr::new("rs")) {
            let relative = path
                .strip_prefix(root)
                .expect("source path is under the root")
                .to_string_lossy()
                .replace('\\', "/");
            sources.push((relative, fs::read(&path).expect("read source file")));
        }
    }
}

#[test]
fn fixture_dir_claim_ac_3_each_read_form_is_refused() {
    crate::test_process::run_test(None, || {
        let needle = temporary_name();
        let module = env_module();
        let cases: Vec<(&str, String)> = vec![
            ("a raw read", format!("let p = {module}::{needle}();")),
            (
                "a read with a path prefix",
                format!("let p = ::{module}::{needle}();"),
            ),
            (
                "a read across lines",
                format!("let p = {module}\n    ::{needle}();"),
            ),
            (
                "an uncalled path",
                format!("let p: PathBuf = {module}::{needle};"),
            ),
            ("an import", format!("use {module}::{needle};")),
            (
                "an import in a group",
                format!("use {module}::{{{needle}, var}};"),
            ),
            ("a glob import", format!("use {module}::*;")),
            ("an aliased import", format!("use {module} as environment;")),
        ];
        for (label, source) in cases {
            let problems = scan_one(&source);
            assert_eq!(problems.len(), 1, "{label}: {problems:?}");
            assert!(
                problems[0].contains("src/example.rs:1"),
                "{label} names no file and line: {}",
                problems[0]
            );
        }

        let var = tmpdir_name();
        for (label, source) in [
            (
                "a read through var",
                format!("let x = env::var(\"{var}\");"),
            ),
            (
                "a read through var_os",
                format!("let x = env::var_os(\"{var}\");"),
            ),
            ("a compile-time read", format!("let x = env!(\"{var}\");")),
        ] {
            let problems = scan_one(&source);
            assert_eq!(problems.len(), 1, "{label}: {problems:?}");
            assert!(
                problems[0].contains("src/example.rs:1"),
                "{label} names no file and line: {}",
                problems[0]
            );
        }

        for (label, source) in [
            ("a set", format!("command.env(\"{var}\", \"/tmp\");")),
            ("a removal", format!("command.env_remove(\"{var}\");")),
        ] {
            let problems = scan_one(&source);
            assert!(problems.is_empty(), "{label}: {problems:?}");
        }
    })
}

#[test]
fn fixture_dir_claim_ac_3_a_broken_tree_is_refused() {
    crate::test_process::run_test(None, || {
        let non_utf8 = [
            (SCAN_HELPER.to_string(), helper_source().into_bytes()),
            ("src/example.rs".to_string(), vec![0xff, 0xfe, b'\n']),
        ];
        let problems = scan_sources(&non_utf8);
        assert_eq!(problems.len(), 1, "a non-utf-8 source is not refused");
        assert!(
            problems[0].contains("not UTF-8"),
            "the source refusal reads {problems:?}"
        );

        let empty = [(SCAN_HELPER.to_string(), b"fn f() {}\n".to_vec())];
        let problems = scan_sources(&empty);
        assert_eq!(problems.len(), 1, "a tree without the rule is not refused");
        assert!(
            problems[0].contains("no read"),
            "the empty-tree refusal reads {problems:?}"
        );

        let allowed = [(SCAN_HELPER.to_string(), helper_source().into_bytes())];
        let problems = scan_sources(&allowed);
        assert!(
            problems.is_empty(),
            "the allowed files are refused: {problems:?}"
        );
    })
}

#[test]
fn fixture_dir_claim_ac_3_the_tree_reads_the_temporary_folder_only_in_the_rule() {
    crate::test_process::run_test(None, || {
        let sources = tree_sources();
        assert!(sources.len() > 100, "the scan read too few sources");
        let problems = scan_sources(&sources);
        assert!(
            problems.is_empty(),
            "the tree reads the system temporary folder outside the rule:\n{}",
            problems.join("\n")
        );
    })
}
