//! The TypeScript parity rerun block in `docs/benchmarks/methodology.md` hands
//! each arm to the scorer as one argument. An operator copies those commands by
//! hand, so a store path that holds a space must still arrive whole, and the
//! page itself is the source of truth these checks read.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::Command;

const PAGE: &str = "docs/benchmarks/methodology.md";
const SECTION: &str = "## TypeScript reference parity";
const ARMS: [&str; 3] = ["devscout-base", "devscout-head", "crg"];

// A path with every character a shell treats specially: field splitting on the
// space and the tab, quoting on both quote characters, parameter expansion on
// `$`, and pathname expansion on `*`.
const HOSTILE_TAIL: &str = " with space\tand 'single' \"double\" $dollar *glob";

#[derive(Debug)]
struct Line {
    page_line: usize,
    text: String,
}

#[derive(Debug)]
struct ScorerCommand {
    page_line: usize,
    text: String,
}

#[derive(Debug)]
struct Page {
    lines: Vec<Line>,
    commands: Vec<ScorerCommand>,
}

/// The section's fenced `sh` block, plus the two scorer commands it holds.
///
/// Every rejection names the page, the section and the fault. A quote left open
/// at the end of a line and a fence that never closes both mean the block cannot
/// be read as shell words, so the reader refuses instead of guessing.
fn read_page(path: &str, text: &str) -> Result<Page, String> {
    let numbered: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line))
        .collect();
    let fault = |detail: String| format!("{path}: section `{SECTION}`: {detail}");

    let heading = numbered
        .iter()
        .position(|(_, line)| *line == SECTION)
        .ok_or_else(|| fault("the page has no TypeScript reference parity heading".to_string()))?;
    let after = &numbered[heading + 1..];
    let end = after
        .iter()
        .position(|(_, line)| line.starts_with("## "))
        .unwrap_or(after.len());
    let section = &after[..end];

    let fences: Vec<usize> = section
        .iter()
        .enumerate()
        .filter(|(_, (_, line))| line.trim_start().starts_with("```"))
        .map(|(index, _)| index)
        .collect();
    let (open, close) = match fences.as_slice() {
        [open, close] if section[*open].1.trim() == "```sh" => (*open, *close),
        _ => {
            return Err(fault(format!(
                "the section must hold one closed `sh` fence, not {} fence lines",
                fences.len()
            )))
        }
    };
    let block = &section[open + 1..close];

    for (page_line, line) in block {
        // An apostrophe inside a comment is prose, not a quote the shell reads.
        if ends_inside_quote(&strip_comment(line)) {
            return Err(fault(format!("line {page_line} ends inside a quote")));
        }
    }

    let mut commands = Vec::new();
    let mut index = 0;
    while index < block.len() {
        let (page_line, line) = block[index];
        let mut joined = line.to_string();
        loop {
            let Some(without_slash) = joined.trim_end().strip_suffix('\\') else {
                break;
            };
            if index + 1 == block.len() {
                break;
            }
            let cut = without_slash.len();
            joined.truncate(cut);
            index += 1;
            joined.push_str(block[index].1);
        }
        let command = strip_comment(&joined);
        let words = words(&command);
        if words.first().map(String::as_str) == Some("python3")
            && words.iter().any(|word| word == "score")
        {
            commands.push(ScorerCommand {
                page_line,
                text: command,
            });
        }
        index += 1;
    }

    if commands.len() != 2 {
        return Err(fault(format!(
            "the block holds {} scorer commands, not two",
            commands.len()
        )));
    }

    Ok(Page {
        lines: block
            .iter()
            .map(|(page_line, line)| Line {
                page_line: *page_line,
                text: line.to_string(),
            })
            .collect(),
        commands,
    })
}

/// Whether a physical line leaves a quote open. Quotes do not continue across
/// lines in the page, so an open quote means the block is not readable.
fn ends_inside_quote(line: &str) -> bool {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !single => escaped = true,
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            _ => {}
        }
    }
    single || double
}

/// The line with any comment removed. `#` starts a comment only at the start of
/// a word outside quotes, so a `#` inside a path or a quoted word stays text.
fn strip_comment(line: &str) -> String {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut word_start = true;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            word_start = false;
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            }
            continue;
        }
        if double {
            match ch {
                '\\' => escaped = true,
                '"' => double = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '\'' => {
                single = true;
                word_start = false;
            }
            '"' => {
                double = true;
                word_start = false;
            }
            '#' if word_start => return line[..index].trim_end().to_string(),
            ch if ch.is_whitespace() => word_start = true,
            _ => word_start = false,
        }
    }
    line.trim_end().to_string()
}

/// The line's words with quotes and escapes removed, so a quoted `score` still
/// counts as the word `score`.
fn words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            in_word = true;
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if double {
            match ch {
                '\\' => escaped = true,
                '"' => double = false,
                _ => current.push(ch),
            }
            continue;
        }
        match ch {
            '\\' => {
                escaped = true;
                in_word = true;
            }
            '\'' => {
                single = true;
                in_word = true;
            }
            '"' => {
                double = true;
                in_word = true;
            }
            ch if ch.is_whitespace() => {
                if in_word {
                    found.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            ch => {
                current.push(ch);
                in_word = true;
            }
        }
    }
    if in_word {
        found.push(current);
    }
    found
}

/// The page lines whose text holds a `$` or a backquote outside single quotes,
/// double quotes and comments. `\$` is an escaped dollar, not an expansion.
fn unquoted_expansions(page: &Page) -> Vec<usize> {
    page.lines
        .iter()
        .filter(|line| has_unquoted_expansion(&line.text))
        .map(|line| line.page_line)
        .collect()
}

fn has_unquoted_expansion(line: &str) -> bool {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut word_start = true;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            word_start = false;
            continue;
        }
        if single {
            if ch == '\'' {
                single = false;
            }
            continue;
        }
        if double {
            match ch {
                '\\' => escaped = true,
                '"' => double = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '\'' => {
                single = true;
                word_start = false;
            }
            '"' => {
                double = true;
                word_start = false;
            }
            '#' if word_start => return false,
            '$' | '`' => return true,
            ch if ch.is_whitespace() => word_start = true,
            _ => word_start = false,
        }
    }
    false
}

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-ts-parity-{prefix}")))
        .canonicalize()
        .expect("canonicalize a temporary directory")
}

fn hostile_path(root: &Path, stem: &str) -> String {
    format!("{}/{stem}{HOSTILE_TAIL}", root.display())
}

/// Run one command under `sh` with `python3` replaced by a recorder, so no
/// interpreter and no scorer file is ever needed.
fn recorded_arguments(dir: &Path, command: &str, store: &str, bench: &str) -> Vec<Vec<u8>> {
    let record = dir.join("arguments");
    let script = dir.join("run.sh");
    fs::write(
        &script,
        format!("python3() {{ printf '%s\\0' \"$@\" > \"$RECORD\"; }}\n{command}\n"),
    )
    .expect("write the runner script");
    let output = Command::new("sh")
        .arg(&script)
        .current_dir(dir)
        .env_clear()
        .env("RECORD", &record)
        .env("STORE", store)
        .env("BENCH", bench)
        .output()
        .expect("start sh");
    assert!(
        output.status.success(),
        "the documented command must run under sh: {output:?}"
    );
    let bytes = fs::read(&record).expect("the recorder must write the arguments");
    let mut arguments: Vec<Vec<u8>> = bytes.split(|byte| *byte == 0).map(<[u8]>::to_vec).collect();
    if arguments.last().is_some_and(Vec::is_empty) {
        arguments.pop();
    }
    arguments
}

fn expected_arguments(command: &str, store: &str, bench: &str) -> Vec<Vec<u8>> {
    let (script, scores) = if command.contains("ts_parity_preregistered.py") {
        (
            format!("{bench}/ts_parity_preregistered.py"),
            "scores-preregistered.json",
        )
    } else {
        ("bench/ts_parity.py".to_string(), "scores.json")
    };
    let mut arguments = vec![
        "-B".to_string(),
        script,
        "score".to_string(),
        "bench/truth/typescript".to_string(),
        format!("{bench}/nx-crg"),
        format!("{store}/{scores}"),
    ];
    for arm in ARMS {
        let out = format!("out-{}", arm.trim_start_matches("devscout-"));
        arguments.push(format!("{arm}={store}/runs/{out}"));
    }
    arguments.into_iter().map(String::into_bytes).collect()
}

/// Nine arguments mean the scorer saw `-B`, the script, `score`, the corpus
/// root, the arm tree, the score file and one argument per arm.
fn arm_arguments_arrive_whole(
    page: &str,
    commands: &[ScorerCommand],
    store: &str,
    bench: &str,
) -> Result<(), String> {
    for command in commands {
        let dir = temp_dir("run");
        let recorded = recorded_arguments(&dir, &command.text, store, bench);
        let expected = expected_arguments(&command.text, store, bench);
        if recorded != expected {
            let shown: Vec<String> = recorded
                .iter()
                .map(|argument| String::from_utf8_lossy(argument).into_owned())
                .collect();
            return Err(format!(
                "{page}: line {}: the scorer recorded {} arguments: {shown:?}",
                command.page_line,
                recorded.len()
            ));
        }
    }
    Ok(())
}

fn page_text() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// A page whose block holds `block`, with a known line layout: the heading is
/// line 1, the fence opens on line 5 and the block starts on line 6.
fn page_with(block: &str) -> String {
    format!("{SECTION}\n\nprose\n\n```sh\n{block}\n```\n\n## Following section\n")
}

const BASE_BLOCK: &str = concat!(
    "arms=\"devscout-base=$STORE/runs/out-base devscout-head=$STORE/runs/out-head",
    " crg=$STORE/runs/out-crg\"\n",
    "python3 -B \"$BENCH/ts_parity_preregistered.py\" score bench/truth/typescript",
    " \"$BENCH/nx-crg\" \"$STORE/scores-preregistered.json\" $arms\n",
    "python3 -B bench/ts_parity.py score bench/truth/typescript \"$BENCH/nx-crg\"",
    " \"$STORE/scores.json\" $arms"
);

#[test]
fn ts_parity_rerun_ac_1_each_arm_reaches_the_scorer_whole() {
    crate::test_process::run_test(None, || {
        let page = read_page(PAGE, &page_text()).expect("the page must parse");
        let root = temp_dir("values");
        let store = hostile_path(&root, "store");
        let bench = hostile_path(&root, "bench");
        arm_arguments_arrive_whole(PAGE, &page.commands, &store, &bench)
            .expect("each scorer command must pass three arm arguments whole");
    })
}

#[test]
fn ts_parity_rerun_ac_2_the_block_quotes_its_expansions() {
    crate::test_process::run_test(None, || {
        let page = read_page(PAGE, &page_text()).expect("the page must parse");
        let unquoted = unquoted_expansions(&page);
        assert!(
            unquoted.is_empty(),
            "{PAGE}: unquoted expansions at lines {unquoted:?}"
        );

        // A comment holds prose and an escaped dollar holds no expansion, so only
        // the assignment's value is unquoted.
        let synthetic = page_with(concat!(
            "# the store at $STORE and `backquote` stay prose\n",
            "escaped=\\$STORE\n",
            "arms=$STORE/runs/out-base\n",
            "python3 -B \"$BENCH/ts_parity_preregistered.py\" score bench/truth/typescript",
            " \"$BENCH/nx-crg\" \"$STORE/scores-preregistered.json\" \"crg=$STORE/runs/out-crg\"\n",
            "python3 -B bench/ts_parity.py score bench/truth/typescript \"$BENCH/nx-crg\"",
            " \"$STORE/scores.json\" \"crg=$STORE/runs/out-crg\""
        ));
        let synthetic = read_page("synthetic", &synthetic).expect("the synthetic page must parse");
        assert_eq!(unquoted_expansions(&synthetic), vec![8]);
    })
}

#[test]
fn ts_parity_rerun_ac_3_the_base_form_fails() {
    crate::test_process::run_test(None, || {
        let text = page_with(BASE_BLOCK);
        let page = read_page("base form", &text).expect("the base form must parse");
        let root = temp_dir("values");
        let store = hostile_path(&root, "store");
        let bench = hostile_path(&root, "bench");
        let failure = arm_arguments_arrive_whole("base form", &page.commands, &store, &bench)
            .expect_err("the base form must not pass the arm arguments whole");
        assert!(failure.contains("line 7"), "{failure}");
        assert!(failure.contains("6 arguments"), "{failure}");
        assert_eq!(unquoted_expansions(&page), vec![7, 8]);
    })
}

#[test]
fn ts_parity_rerun_ac_4_one_failure_for_an_unreadable_page() {
    crate::test_process::run_test(None, || {
        let faults = [
        (
            "heading",
            "# A page without the section\n\n## Another section\n\n```sh\npython3 -B x.py score y\n```\n"
                .to_string(),
        ),
        (
            "fence",
            format!(
                "{SECTION}\n\n```sh\npython3 -B \"$BENCH/a.py\" score x\n```\n\n```sh\npython3 -B \"$BENCH/b.py\" score y\n```\n"
            ),
        ),
        (
            "fence",
            format!("{SECTION}\n\n```sh\npython3 -B \"$BENCH/a.py\" score x\n"),
        ),
        (
            "quote",
            format!("{SECTION}\n\n```sh\npython3 -B \"$BENCH/a.py score x\n```\n"),
        ),
        (
            "scorer commands",
            format!("{SECTION}\n\n```sh\npython3 -B \"$BENCH/a.py\" score x\n```\n"),
        ),
    ];
        for (fault, text) in faults {
            let failure = read_page(PAGE, &text).expect_err("the reader must refuse the page");
            assert!(failure.contains(PAGE), "{failure}");
            assert!(failure.contains(SECTION), "{failure}");
            assert!(failure.contains(fault), "{failure}");
        }
    })
}
