use super::*;

fn unique_temp_dir(prefix: &str) -> crate::test_process::TestPath {
    crate::test_process::fresh_dir(&format!("scout-hookio-rs-{prefix}"))
}

fn bash_repo() -> crate::test_process::TestPath {
    let root = unique_temp_dir("bash-repo");
    fs::create_dir_all(root.join(".scout")).unwrap();
    root
}

// `'line of output\n'.repeat(40)` -- > MIN_STDOUT_BYTES (256) so it clears
// the size gate.
fn big_stdout() -> String {
    "line of output\n".repeat(40)
}

// Builds a harness-shaped bash payload (defaults `stderr: ""`,
// `interrupted: false`, `isImage: false`, `noOutputExpected: false`).
fn bash_payload(root: &Path, command: &str, stdout: &str, session: &str) -> String {
    format!(
        r#"{{"session_id":"{session}","cwd":{cwd},"tool_name":"Bash","tool_input":{{"command":{command},"description":"test"}},"tool_response":{{"stdout":{stdout},"stderr":"","interrupted":false,"isImage":false,"noOutputExpected":false}}}}"#,
        cwd = serde_json::to_string(&root.to_string_lossy()).unwrap(),
        command = serde_json::to_string(command).unwrap(),
        stdout = serde_json::to_string(stdout).unwrap(),
    )
}

fn run_bash_str(payload: &str) -> String {
    String::from_utf8(run_bash(payload.as_bytes())).unwrap()
}

// rtk read dedupes; glob or pipe forms do not.
#[test]
fn rtk_read_dedupes_glob_or_pipe_forms_do_not() {
    crate::test_process::run_test(None, || {
        let root = bash_repo();
        let big = big_stdout();
        assert_eq!(
            run_bash_str(&bash_payload(&root, "rtk read src/a.ts", &big, "b1")),
            ""
        );
        assert!(
            run_bash_str(&bash_payload(&root, "rtk read src/a.ts", &big, "b1"))
                .contains("devscout: identical output")
        );
        assert_eq!(
            run_bash_str(&bash_payload(&root, "rtk read src/*.ts", &big, "b1")),
            ""
        );
        assert_eq!(
            run_bash_str(&bash_payload(&root, "rtk read src/*.ts", &big, "b1")),
            ""
        );
        assert_eq!(
            run_bash_str(&bash_payload(&root, "rtk read a.ts | head", &big, "b1")),
            ""
        );
    })
}

// rtk read --max-lines is a distinct cache key from the full read.
#[test]
fn rtk_read_max_lines_is_distinct_cache_key_from_full_read() {
    crate::test_process::run_test(None, || {
        let root = bash_repo();
        let big = big_stdout();
        assert_eq!(
            run_bash_str(&bash_payload(
                &root,
                "rtk read src/a.ts --max-lines 50",
                &big,
                "b1"
            )),
            ""
        );
        assert_eq!(
            run_bash_str(&bash_payload(&root, "rtk read src/a.ts", &big, "b1")),
            ""
        );
        assert!(run_bash_str(&bash_payload(
            &root,
            "rtk read src/a.ts --max-lines 50",
            &big,
            "b1"
        ))
        .contains("devscout: identical output"));
    })
}

// -- count_lines ------------------------------------------------------

#[test]
fn count_lines_matches_node_semantics() {
    crate::test_process::run_test(None, || {
        assert_eq!(count_lines(""), 0);
        assert_eq!(count_lines("a"), 1);
        assert_eq!(count_lines("a\n"), 1);
        assert_eq!(count_lines("a\nb"), 2);
        assert_eq!(count_lines("a\nb\n"), 2);
        assert_eq!(count_lines("\n"), 1);
    })
}

// -- short_sha ----------------------------------------------------------

#[test]
fn short_sha_takes_first_eight_hex_chars() {
    crate::test_process::run_test(None, || {
        let hex = sha256_hex(b"abc");
        assert_eq!(short_sha(&hex), &hex[..8]);
        assert_eq!(short_sha(&hex).len(), 8);
    })
}

// -- normalize_command --------------------------------------------------

#[test]
fn normalize_command_strips_rtk_and_rtk_proxy_prefixes() {
    crate::test_process::run_test(None, || {
        assert_eq!(normalize_command("git status"), "git status");
        assert_eq!(normalize_command("  git status  "), "git status");
        assert_eq!(normalize_command("rtk git status"), "git status");
        assert_eq!(normalize_command("rtk proxy git status"), "git status");
        assert_eq!(normalize_command("rtkgit status"), "rtkgit status");
    })
}

// -- match_git_show / classify_bash -------------------------------------

#[test]
fn git_show_matches_bare_form() {
    crate::test_process::run_test(None, || {
        let (c, r, p) = match_git_show("git show origin/main:src/a.ts").unwrap();
        assert_eq!(c, None);
        assert_eq!(r, "origin/main");
        assert_eq!(p, "src/a.ts");
    })
}

#[test]
fn git_show_matches_dash_c_form() {
    crate::test_process::run_test(None, || {
        let (c, r, p) = match_git_show("git -C /tmp/repo show HEAD:src/a.ts").unwrap();
        assert_eq!(c, Some("/tmp/repo"));
        assert_eq!(r, "HEAD");
        assert_eq!(p, "src/a.ts");
    })
}

#[test]
fn git_show_rejects_non_matching_shapes() {
    crate::test_process::run_test(None, || {
        assert!(match_git_show("git status").is_none());
        assert!(match_git_show("git show x").is_none()); // no colon
        assert!(match_git_show("git show :path").is_none()); // empty ref
        assert!(match_git_show("git show ref:").is_none()); // empty path
    })
}

#[test]
fn cat_matches_single_token_only() {
    crate::test_process::run_test(None, || {
        assert_eq!(match_cat("cat src/a.ts"), Some("src/a.ts"));
        assert_eq!(match_cat("cat src/a.ts extra"), None);
        assert_eq!(match_cat("cat"), None);
    })
}

#[test]
fn cat_glob_and_pipe_are_excluded_by_classify() {
    crate::test_process::run_test(None, || {
        assert!(has_forbidden_chars("src/*.ts"));
        assert!(classify_bash("cat src/*.ts", Some("/tmp")).is_none());
        assert!(classify_bash("cat a.ts | head", Some("/tmp")).is_none()); // doesn't even match `cat` shape
    })
}

fn absolute_fixture_path(relative: &str) -> PathBuf {
    let cwd = env::current_dir().unwrap();
    cwd.ancestors().last().unwrap().join(relative)
}

#[test]
fn classify_git_c_anchors_to_dash_c_dir_ignoring_cwd() {
    crate::test_process::run_test(None, || {
        let repo = absolute_fixture_path("repo-root");
        let cwd = absolute_fixture_path("somewhere/else");
        let command = format!("git -C {} show HEAD:src/a.ts", repo.display());
        let target = classify_bash(&command, cwd.to_str()).unwrap();
        assert_eq!(target.anchor_path, repo.join("src/a.ts"));
    })
}

#[test]
fn classify_cat_resolves_relative_against_cwd() {
    crate::test_process::run_test(None, || {
        let cwd = absolute_fixture_path("repo-root");
        let target = classify_bash("cat src/a.ts", cwd.to_str()).unwrap();
        assert_eq!(target.anchor_path, cwd.join("src/a.ts"));
    })
}

// -- match_rtk_read / classify_bash rtk-read branch ----------------------

#[test]
fn rtk_read_matches_bare_form() {
    crate::test_process::run_test(None, || {
        assert_eq!(match_rtk_read("read src/a.ts"), Some("src/a.ts"));
    })
}

#[test]
fn rtk_read_matches_and_excludes_trailing_flags_from_capture() {
    crate::test_process::run_test(None, || {
        // The read pattern is not end-anchored -- flags after the first token
        // are tolerated but not part of the captured path.
        assert_eq!(
            match_rtk_read("read src/a.ts --max-lines 50"),
            Some("src/a.ts")
        );
    })
}

#[test]
fn rtk_read_rejects_non_matching_shapes() {
    crate::test_process::run_test(None, || {
        assert_eq!(match_rtk_read("cat src/a.ts"), None); // wrong verb
        assert_eq!(match_rtk_read("read"), None); // no trailing space, no path
        assert_eq!(match_rtk_read("read "), None); // trailing space, empty path (\S+ needs >=1 char)
        assert_eq!(match_rtk_read("read  src/a.ts"), None); // double space -- \S+ can't start on whitespace
        assert_eq!(match_rtk_read("aread src/a.ts"), None); // not a prefix match
    })
}

#[test]
fn rtk_read_glob_is_excluded_by_classify() {
    crate::test_process::run_test(None, || {
        assert!(classify_bash("read src/*.ts", Some("/tmp")).is_none());
    })
}

// Behavioral subtlety: unlike `match_cat` (end-anchored, so it rejects
// `cat a.ts | head` outright because the whole remainder must be the path),
// `match_rtk_read` is NOT end-anchored. It only ever captures the FIRST
// whitespace-delimited token, so "read a.ts | head" DOES classify -- anchor
// path "a.ts" -- and the pipe/trailing text never reaches the metacharacter
// guard (it isn't part of the captured token). The command still dedupes
// correctly (keyed on the FULL normalized string, pipe included, per
// `handle_bash`'s cache-key contract), so this is not a correctness bug --
// just a sharper trigger condition than `cat`'s for what counts as a
// "read-shaped" command.
#[test]
fn rtk_read_pipe_form_still_classifies_first_token_only() {
    crate::test_process::run_test(None, || {
        let cwd = absolute_fixture_path("tmp");
        let target = classify_bash("read a.ts | head", cwd.to_str()).unwrap();
        assert_eq!(target.anchor_path, cwd.join("a.ts"));
    })
}

#[test]
fn classify_rtk_read_resolves_relative_against_cwd() {
    crate::test_process::run_test(None, || {
        let cwd = absolute_fixture_path("repo-root");
        let target = classify_bash("read src/a.ts", cwd.to_str()).unwrap();
        assert_eq!(target.anchor_path, cwd.join("src/a.ts"));
    })
}

#[test]
fn classify_rtk_read_absolute_path_passes_through() {
    crate::test_process::run_test(None, || {
        let path = absolute_fixture_path("abs/src/a.ts");
        let cwd = absolute_fixture_path("repo-root");
        let target = classify_bash(&format!("read {}", path.display()), cwd.to_str()).unwrap();
        assert_eq!(target.anchor_path, path);
    })
}

#[test]
fn classify_rtk_read_flags_stay_out_of_anchor_path_but_flagged_and_bare_forms_are_still_distinct_commands(
) {
    crate::test_process::run_test(None, || {
        // classify() only ever sees the anchor path; the cache key distinction
        // between `read FILE` and `read FILE --max-lines 50` lives one layer up
        // (handle_bash keys on the full normalized string) -- covered by the
        // full-pipeline test rtk_read_max_lines_is_distinct_cache_key below.
        let bare = classify_bash("read src/a.ts", Some("/repo-root")).unwrap();
        let flagged = classify_bash("read src/a.ts --max-lines 50", Some("/repo-root")).unwrap();
        assert_eq!(bare.anchor_path, flagged.anchor_path);
    })
}

// -- envelope / stub_envelope shape --------------------------------------

#[test]
fn envelope_field_order_matches_node() {
    crate::test_process::run_test(None, || {
        let out = envelope("additionalContext", JVal::string("hi"));
        assert_eq!(
            out,
            r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"hi"}}"#
        );
    })
}

#[test]
fn stub_envelope_legacy_text_shape_when_no_orig_file() {
    crate::test_process::run_test(None, || {
        let out = stub_envelope("stub", None, "/a/b.ts", 3);
        assert_eq!(
            out,
            r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":{"type":"text","text":"stub"}}}"#
        );
    })
}

#[test]
fn stub_envelope_file_shape_defaults_missing_fields() {
    crate::test_process::run_test(None, || {
        let orig = JVal::object(vec![("filePath", JVal::string("/a/b.ts"))]);
        let out = stub_envelope("stub", Some(&orig), "/a/b.ts", 7);
        assert_eq!(
            out,
            r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":{"type":"text","file":{"filePath":"/a/b.ts","content":"stub","numLines":1,"startLine":1,"totalLines":7}}}}"#
        );
    })
}

#[test]
fn stub_envelope_null_orig_file_falls_back_to_legacy_shape() {
    crate::test_process::run_test(None, || {
        let out = stub_envelope("stub", Some(&JVal::Null), "/a/b.ts", 3);
        assert_eq!(
            out,
            r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":{"type":"text","text":"stub"}}}"#
        );
    })
}

// -- mirror_with_stdout ---------------------------------------------------

#[test]
fn mirror_with_stdout_preserves_original_key_order() {
    crate::test_process::run_test(None, || {
        let resp = JVal::object(vec![
            ("stdout", JVal::string("orig")),
            ("stderr", JVal::string("")),
            ("interrupted", JVal::Bool(false)),
        ]);
        let mirrored = mirror_with_stdout(&resp, "stub");
        let out = serde_json::to_string(&mirrored).unwrap();
        assert_eq!(out, r#"{"stdout":"stub","stderr":"","interrupted":false}"#);
    })
}

// -- run_read / run_bash fail-open boundary ------------------------------

#[test]
fn run_read_malformed_json_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        assert_eq!(run_read(b"{ not json"), Vec::<u8>::new());
    })
}

#[test]
fn run_read_non_utf8_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        assert_eq!(run_read(&[0xff, 0xfe, 0x00]), Vec::<u8>::new());
    })
}

#[test]
fn run_read_missing_fields_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        assert_eq!(run_read(b"{}"), Vec::<u8>::new());
    })
}

#[test]
fn run_bash_malformed_json_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        assert_eq!(run_bash(b"not json at all"), Vec::<u8>::new());
    })
}

#[test]
fn run_bash_missing_fields_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        assert_eq!(run_bash(b"{}"), Vec::<u8>::new());
    })
}

#[test]
fn run_read_no_scout_root_fails_open_empty_output() {
    crate::test_process::run_test(None, || {
        // A real file_path/tool_response but no `.scout` anywhere above it
        // (temp dir root) -- must produce empty output, not an error exit.
        let dir = crate::test_process::fresh_dir("scout-hookio-noroot");
        let file = dir.join("a.ts");
        std::fs::write(&file, "hello\n").unwrap();
        let payload = format!(
            r#"{{"session_id":"s1","tool_input":{{"file_path":"{}"}},"tool_response":{{"text":"hello\n"}}}}"#,
            file.to_string_lossy().replace('\\', "\\\\")
        );
        assert_eq!(run_read(payload.as_bytes()), Vec::<u8>::new());
    })
}
