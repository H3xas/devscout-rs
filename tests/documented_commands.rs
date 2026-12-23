//! Every `console` block of the executed pages must equal what the built binary
//! prints for its own commands on a fresh copy of `docs/sample/`.
//!
//! The pages come from the Git index, the sample comes from the files the index
//! lists, and each page runs in its own sandbox. A documented line that no
//! longer matches fails the test and names the page, the command line and both
//! outputs. A command that exits with another status than the page declares also
//! fails, and its failure shows the expected lines and the actual output, so
//! there is no bless mode and no way to turn a check off.
//!
//! SAFETY: every spawned process gets `HOME`, `SCOUT_REGISTRY` and `SCOUT_CONTENT_DB`
//! inside the sandbox, and every inherited `SCOUT_` and `GIT_` variable is
//! removed from its start, the Git starts included, so a run reads and writes
//! nothing outside its own sandbox.

mod test_process;

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

const SAMPLE_DIR: &str = "docs/sample";
const README: &str = "README.md";
const TUTORIAL: &str = "docs/getting-started.md";
const GUIDES_DIR: &str = "docs/guides";
const DOCS_INDEX: &str = "docs/README.md";
const LLMS_TXT: &str = "llms.txt";

#[derive(Debug)]
struct Refusal {
    page: String,
    line: usize,
    what: String,
}

impl Refusal {
    fn new(page: &str, line: usize, what: &str) -> Refusal {
        Refusal {
            page: page.to_string(),
            line,
            what: what.to_string(),
        }
    }

    fn message(&self) -> String {
        format!(
            "{}:{}: cannot run this console block: {}",
            self.page, self.line, self.what
        )
    }
}

#[derive(Debug)]
struct Step {
    line: usize,
    argv: Vec<String>,
    status: i32,
    expected: Vec<String>,
}

#[derive(Debug)]
struct Block {
    #[allow(dead_code)]
    fence_line: usize,
    steps: Vec<Step>,
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_page(path: &str) -> String {
    fs::read_to_string(manifest_dir().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

/// A Git start built from `vars`: every inherited `GIT_` and `SCOUT_` name is
/// removed and the fixture Git identity is set.
///
/// The runner gives this builder the process environment, so a hook that
/// exported a `SCOUT_` name cannot reach a Git process the runner starts.
fn git_command_from(vars: &[(OsString, OsString)]) -> test_process::TestCommand {
    let mut command = test_process::git_command_from(vars);
    for (name, _) in vars {
        if test_process::is_inherited_scout_name(name) {
            command.env_remove(name);
        }
    }
    command
}

/// Runs `git` through the runner Git builder, so every inherited `GIT_` and
/// `SCOUT_` name is already gone and a hook that set `GIT_DIR` cannot point
/// this process at another repository.
fn git_output(dir: &Path, args: &[&str]) -> Output {
    git_command_from(&env::vars_os().collect::<Vec<_>>())
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("cannot run git {:?}: {error}", args))
}

fn git_lines(dir: &Path, args: &[&str]) -> Vec<String> {
    let output = git_output(dir, args);
    assert!(
        output.status.success(),
        "git {args:?} failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .filter(|line| !line.is_empty())
        .collect()
}

/// The executed pages, in run order: the README, the tutorial and every tracked
/// guide. A missing README or tutorial is a failure, not an empty run.
fn executed_pages() -> Vec<String> {
    let listed = git_lines(
        &manifest_dir(),
        &["ls-files", "--", README, TUTORIAL, GUIDES_DIR],
    );
    let pages: Vec<String> = listed
        .into_iter()
        .filter(|path| path == README || path == TUTORIAL || path.ends_with(".md"))
        .collect();
    for required in [README, TUTORIAL] {
        assert!(
            pages.iter().any(|page| page == required),
            "git ls-files does not list {required}"
        );
    }
    pages
}

/// The sample files the index lists, as paths relative to `docs/sample/`.
fn sample_files() -> Vec<String> {
    git_lines(&manifest_dir(), &["ls-files", "--", SAMPLE_DIR])
        .into_iter()
        .map(|path| {
            path.strip_prefix(SAMPLE_DIR)
                .unwrap_or_else(|| panic!("{path} is not under {SAMPLE_DIR}/"))
                .trim_start_matches('/')
                .to_string()
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Container<'a> {
    Top,
    Quote(&'a str),
    List(usize),
    Unreadable,
}

impl Container<'_> {
    fn content(self, line: &str) -> Option<&str> {
        match self {
            Self::Top => Some(line),
            Self::Quote(prefix) => line
                .strip_prefix(prefix)
                .or_else(|| (line.trim_end() == prefix.trim_end()).then_some("")),
            Self::List(column) => line.strip_prefix(&" ".repeat(column)),
            Self::Unreadable => None,
        }
    }

    fn body(self, line: &str) -> Option<&str> {
        self.content(line).or_else(|| {
            if line.is_empty() || line.bytes().all(|byte| byte == b' ') {
                Some("")
            } else {
                // A fence in another context is literal payload until the matching close.
                fence_at(line, None)
                    .filter(|fence| fence.info.trim().is_empty())
                    .map(|_| line)
            }
        })
    }
}

struct Fence<'a> {
    markers: &'a str,
    info: &'a str,
    container: Container<'a>,
}

fn list_item(line: &str) -> Option<(usize, &str)> {
    let bytes = line.as_bytes();
    let width = match bytes.first()? {
        b'-' | b'+' | b'*' => 1,
        b'0'..=b'9' => {
            let digits = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
        _ => return None,
    };
    let spaces = bytes[width..]
        .iter()
        .take_while(|byte| **byte == b' ')
        .count();
    (spaces > 0).then(|| (width + spaces, &line[width + spaces..]))
}

fn fence_markers(line: &str) -> Option<(&str, &str)> {
    let marker = line.as_bytes().first()?;
    if !matches!(marker, b'`' | b'~') {
        return None;
    }
    let length = line.bytes().take_while(|byte| byte == marker).count();
    (length >= 3).then(|| (&line[..length], &line[length..]))
}

fn fence_at(line: &str, list_column: Option<usize>) -> Option<Fence<'_>> {
    let (content, container) = if let Some((column, content)) = list_item(line) {
        (content, Container::List(column))
    } else if line.starts_with('>') {
        let mut length = 0;
        while line.as_bytes().get(length) == Some(&b'>') {
            length += 1;
            while line.as_bytes().get(length) == Some(&b' ') {
                length += 1;
            }
        }
        (&line[length..], Container::Quote(&line[..length]))
    } else if let Some(column) = list_column {
        match line.strip_prefix(&" ".repeat(column)) {
            Some(content) => (content, Container::List(column)),
            None => (line, Container::Top),
        }
    } else {
        (line, Container::Top)
    };
    let trimmed = content.trim_start();
    let container = if trimmed.len() == content.len() {
        container
    } else {
        Container::Unreadable
    };
    let (markers, info) = fence_markers(trimmed)?;
    Some(Fence {
        markers,
        info,
        container,
    })
}

fn is_fence_close(line: &str, fence: &Fence<'_>) -> bool {
    let Some(content) = fence.container.content(line) else {
        return false;
    };
    let content = if matches!(fence.container, Container::Top) {
        content.trim_start()
    } else {
        content
    };
    let Some((markers, rest)) = fence_markers(content) else {
        return false;
    };
    markers.starts_with(&fence.markers[..1])
        && markers.len() >= fence.markers.len()
        && rest.trim().is_empty()
}

fn parse_page(page: &str, text: &str) -> Result<Vec<Block>, Refusal> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0;
    let mut list_column = None;
    while index < lines.len() {
        let line = lines[index];
        if let Some((column, _)) = list_item(line) {
            list_column = Some(column);
        } else if !line.trim().is_empty()
            && list_column.is_some_and(|column| !line.starts_with(&" ".repeat(column)))
        {
            list_column = None;
        }
        let Some(fence) = fence_at(line, list_column) else {
            index += 1;
            continue;
        };
        let words: Vec<&str> = fence.info.split_whitespace().collect();
        let is_console = words
            .first()
            .is_some_and(|word| word.eq_ignore_ascii_case("console"));
        let close = (index + 1..lines.len()).find(|cursor| is_fence_close(lines[*cursor], &fence));
        if !is_console {
            index = close.map_or(lines.len(), |line| line + 1);
            continue;
        }
        let fence_line = index + 1;
        if words.len() > 1 {
            return Err(Refusal::new(
                page,
                fence_line,
                "an info string with a word after `console`",
            ));
        }
        let unreadable = |line| Refusal::new(page, line, "unreadable console declaration");
        let end = close.ok_or_else(|| unreadable(fence_line))?;
        let body: Vec<&str> = lines[index + 1..end]
            .iter()
            .enumerate()
            .map(|(offset, line)| {
                fence
                    .container
                    .body(line)
                    .ok_or_else(|| unreadable(fence_line + 1 + offset))
            })
            .collect::<Result<_, _>>()?;
        blocks.push(parse_block(page, fence_line, &body)?);
        index = end + 1;
    }
    Ok(blocks)
}

fn parse_block(page: &str, fence_line: usize, body: &[&str]) -> Result<Block, Refusal> {
    let mut steps = Vec::new();
    let mut index = 0;
    // A blank layout line before the first command is not content, so the prefix
    // is consumed once here rather than filtered out of the whole body.
    while index < body.len() && body[index].trim().is_empty() {
        index += 1;
    }
    while index < body.len() {
        let text = body[index];
        let line = fence_line + 1 + index;
        if !text.starts_with("$ ") {
            return Err(Refusal::new(
                page,
                line,
                "a non-blank line before the first `$ ` line of the block",
            ));
        }
        let argv = split_command(page, line, &text[2..])?;
        if argv.first().map(String::as_str) != Some("devscout") {
            return Err(Refusal::new(
                page,
                line,
                "a command whose first word is not `devscout`",
            ));
        }
        index += 1;
        let mut status = 0;
        if let Some(rest) = body.get(index).and_then(|line| line.strip_prefix("? ")) {
            status = parse_status(page, fence_line + 1 + index, rest)?;
            index += 1;
        }
        let mut expected = Vec::new();
        while index < body.len() && !body[index].starts_with("$ ") {
            expected.push(body[index].to_string());
            index += 1;
        }
        while expected.last().is_some_and(|line| line.trim().is_empty()) {
            expected.pop();
        }
        steps.push(Step {
            line,
            argv,
            status,
            expected,
        });
    }
    Ok(Block { fence_line, steps })
}

fn parse_status(page: &str, line: usize, rest: &str) -> Result<i32, Refusal> {
    let value = rest.trim();
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(Refusal::new(
            page,
            line,
            "a status line whose value is not one integer",
        ));
    }
    value
        .parse()
        .map_err(|_| Refusal::new(page, line, "a status line whose value is not one integer"))
}

const SHELL_CHARS: &[char] = &[
    '`', '|', '&', ';', '<', '>', '$', '(', ')', '*', '?', '[', ']', '{', '}', '~', '#', '\\',
];

fn split_command(page: &str, line: usize, text: &str) -> Result<Vec<String>, Refusal> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for ch in text.chars() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
                started = true;
            }
            Some(_) => {
                if ch == '"' {
                    quote = None;
                } else if SHELL_CHARS.contains(&ch) {
                    return Err(Refusal::new(
                        page,
                        line,
                        "a backtick or a shell character outside single quotes",
                    ));
                } else {
                    current.push(ch);
                }
                started = true;
            }
            None => {
                if ch == ' ' || ch == '\t' {
                    if started {
                        words.push(std::mem::take(&mut current));
                        started = false;
                    }
                } else if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                    started = true;
                } else if SHELL_CHARS.contains(&ch) {
                    return Err(Refusal::new(
                        page,
                        line,
                        "a backtick or a shell character outside single quotes",
                    ));
                } else {
                    current.push(ch);
                    started = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err(Refusal::new(page, line, "a command with an unclosed quote"));
    }
    if started {
        words.push(current);
    }
    Ok(words)
}

#[derive(Debug)]
struct Sandbox {
    base: test_process::TestPath,
    repo: test_process::TestPath,
    home: test_process::TestPath,
}

impl Sandbox {
    fn new(page: &str) -> Sandbox {
        let label: String = page
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let base = test_process::fresh_dir(&format!("devscout-documented-commands-{label}"));
        let repo = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&repo).expect("create sandbox repository");
        fs::create_dir_all(&home).expect("create sandbox home");
        let source = manifest_dir().join(SAMPLE_DIR);
        for relative in sample_files() {
            let target = repo.join(&relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).expect("create sandbox directory");
            }
            fs::copy(source.join(&relative), &target).expect("copy a sample file");
        }
        let sandbox = Sandbox { base, repo, home };
        sandbox.init_git();
        sandbox
    }

    /// One commit, built without `git commit` so that no hook or signing rule of
    /// the operator's Git configuration changes the sandbox.
    fn init_git(&self) {
        assert!(
            git_output(&self.repo, &["init", "-q", "."])
                .status
                .success(),
            "git init failed in {}",
            self.repo.display()
        );
        assert!(
            git_output(&self.repo, &["add", "-A"]).status.success(),
            "git add failed in {}",
            self.repo.display()
        );
        let tree = git_lines(&self.repo, &["write-tree"]).remove(0);
        let output = git_output(&self.repo, &["commit-tree", tree.as_str(), "-m", "init"]);
        assert!(
            output.status.success(),
            "git commit-tree failed: {output:?}"
        );
        let commit_id = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert!(
            git_output(&self.repo, &["update-ref", "refs/heads/master", &commit_id])
                .status
                .success(),
            "git update-ref failed"
        );
        assert!(
            git_output(&self.repo, &["symbolic-ref", "HEAD", "refs/heads/master"])
                .status
                .success(),
            "git symbolic-ref failed"
        );
    }

    fn registry(&self) -> test_process::TestPath {
        self.home.join("repos.json")
    }

    fn command(&self, argv: &[String]) -> test_process::TestCommand {
        let mut command = test_process::devscout_command();
        command
            .args(argv)
            .current_dir(&self.repo)
            .stdin(Stdio::null());
        command
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.registry())
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"));
        command
    }

    /// Standard output and standard error go to one file, so the comparison
    /// sees them in the order the command wrote them.
    fn run(&self, step: &Step) -> (String, i32) {
        let merged = self.base.join("merged.out");
        let file = fs::File::create(&merged).expect("create the merged output file");
        let mut command = self.command(&step.argv[1..]);
        command.stdout(Stdio::from(
            file.try_clone().expect("duplicate the output file"),
        ));
        command.stderr(Stdio::from(
            file.try_clone().expect("duplicate the output file"),
        ));
        let status = command.status().expect("the built binary must run");
        let text = fs::read_to_string(&merged).unwrap_or_default();
        (text, status.code().unwrap_or(-1))
    }
}

const NO_LINES: &str = "(no lines)";

/// Builds the evidence that both mismatch kinds share, so a reader gets the
/// same expected and actual text whichever check failed first.
fn mismatch_body(step: &Step, actual: &str) -> String {
    let expected = if step.expected.is_empty() {
        NO_LINES.to_string()
    } else {
        step.expected.join("\n")
    };
    let actual = if actual.is_empty() { NO_LINES } else { actual };
    format!("expected:\n{expected}\nactual:\n{actual}")
}

fn compare(page: &str, step: &Step, actual: &str, status: i32) -> Result<(), String> {
    let command = format!("devscout {}", step.argv[1..].join(" "));
    if status != step.status {
        return Err(format!(
            "{page}:{}: `{command}` exited with status {status}, but the page declares {}\n{}",
            step.line,
            step.status,
            mismatch_body(step, actual)
        ));
    }
    let trimmed = actual.strip_suffix('\n').unwrap_or(actual);
    let actual_lines: Vec<String> = trimmed.lines().map(str::to_string).collect();
    if lines_match(&step.expected, &actual_lines) {
        return Ok(());
    }
    Err(format!(
        "{page}:{}: `{command}` printed output that does not match its documented example\n{}",
        step.line,
        mismatch_body(step, actual)
    ))
}

const ELISION: &str = "...";

fn lines_match(pattern: &[String], actual: &[String]) -> bool {
    let rows = pattern.len();
    let columns = actual.len();
    let mut table = vec![vec![false; columns + 1]; rows + 1];
    table[rows][columns] = true;
    for row in (0..rows).rev() {
        for column in (0..=columns).rev() {
            table[row][column] = if pattern[row] == ELISION {
                table[row + 1][column] || (column < columns && table[row][column + 1])
            } else {
                column < columns
                    && line_matches(&pattern[row], &actual[column])
                    && table[row + 1][column + 1]
            };
        }
    }
    table[0][0]
}

fn line_matches(pattern: &str, actual: &str) -> bool {
    let parts: Vec<&str> = pattern.split(ELISION).collect();
    if parts.len() == 1 {
        return pattern == actual;
    }
    let first = parts[0];
    let last = parts[parts.len() - 1];
    if !actual.starts_with(first) || !actual.ends_with(last) {
        return false;
    }
    if actual.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &actual[first.len()..actual.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

fn run_blocks(page: &str, blocks: &[Block]) -> Result<Sandbox, String> {
    let sandbox = Sandbox::new(page);
    for block in blocks {
        for step in &block.steps {
            let (actual, status) = sandbox.run(step);
            compare(page, step, &actual, status)?;
        }
    }
    Ok(sandbox)
}

fn run_page_text(page: &str, text: &str) -> Result<Sandbox, String> {
    let blocks = parse_page(page, text).map_err(|refusal| refusal.message())?;
    if blocks.is_empty() {
        return Err(format!("{page} holds no console block"));
    }
    run_blocks(page, &blocks)
}

/// Runs every console block of a page. A guide that has none is skipped, while
/// the README and the tutorial must each hold at least one.
fn run_page(page: &str) -> Result<Option<Sandbox>, String> {
    let text = read_page(page);
    let blocks = parse_page(page, &text).map_err(|refusal| refusal.message())?;
    if blocks.is_empty() {
        if page == README || page == TUTORIAL {
            return Err(format!("{page} holds no console block"));
        }
        return Ok(None);
    }
    run_blocks(page, &blocks).map(Some)
}

fn checkout_status() -> String {
    let output = git_output(&manifest_dir(), &["status", "--porcelain"]);
    assert!(output.status.success(), "git status failed in the checkout");
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn step_of(argv: &[&str]) -> Step {
    Step {
        line: 1,
        argv: std::iter::once("devscout".to_string())
            .chain(argv.iter().map(|arg| arg.to_string()))
            .collect(),
        status: 0,
        expected: Vec::new(),
    }
}

/// Runs one command in a fresh sandbox whose index the binary itself built.
fn run_one(argv: &[&str]) -> String {
    let sandbox = Sandbox::new("probe");
    let init = sandbox.run(&step_of(&["init", "--no-hooks"]));
    assert_eq!(init.1, 0, "init failed in a fresh sandbox:\n{}", init.0);
    sandbox.run(&step_of(argv)).0
}

#[test]
fn documented_commands_ac_1_sample_repository_answers_every_verb() {
    crate::test_process::run_test(None, || {
        let files = sample_files();
        assert!(
            !files.is_empty() && files.len() <= 12,
            "{SAMPLE_DIR}/ must hold 12 files or fewer, found {}",
            files.len()
        );
        for file in &files {
            let name = Path::new(file)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(file);
            for manifest in [
                "Cargo.toml",
                "package.json",
                "tsconfig.json",
                ".sln",
                ".csproj",
            ] {
                assert!(
                    name != manifest && !name.ends_with(".sln") && !name.ends_with(".csproj"),
                    "{SAMPLE_DIR}/{file} is a build manifest"
                );
            }
        }

        let census = Sandbox::new("census")
            .run(&step_of(&["init", "--no-hooks"]))
            .0;
        let languages = census
            .lines()
            .find(|line| line.starts_with("languages:"))
            .unwrap_or_else(|| panic!("init printed no languages line:\n{census}"));
        for suffix in [".cs", ".ts", ".rs"] {
            assert!(
                languages.contains(suffix),
                "the languages line does not name {suffix} files: {languages}"
            );
        }

        for argv in [
            ["find", "Order"],
            ["refs", "IOrderRepository"],
            ["read", "OrderService.Place"],
            ["impact", "src/OrderRepository.cs"],
            ["tests", "OrderService"],
        ] {
            let output = run_one(&argv);
            assert!(
                !output.trim().is_empty(),
                "`devscout {}` printed nothing on the sample",
                argv.join(" ")
            );
        }

        for symbol in ["IOrderRepository", "newOrder", "src/lib.rs#carts::Cart"] {
            let output = run_one(&["refs", symbol]);
            assert!(
                !output.trim().is_empty(),
                "`devscout refs {symbol}` printed nothing on the sample"
            );
        }
    })
}

#[test]
fn documented_commands_ac_2_tutorial_is_numbered_and_indexed() {
    crate::test_process::run_test(None, || {
        let page = read_page(TUTORIAL);
        let headings: Vec<(usize, String)> = page
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .filter_map(|heading| {
                let (number, title) = heading.split_once(". ")?;
                let number = number.parse::<usize>().ok()?;
                Some((number, title.to_string()))
            })
            .collect();
        assert!(
            headings.len() >= 5,
            "{TUTORIAL} has {} numbered sections, expected at least 5",
            headings.len()
        );
        for (position, (number, _)) in headings.iter().enumerate() {
            assert_eq!(
                *number,
                position + 1,
                "{TUTORIAL} section numbers are not in order"
            );
        }

        let contents = page
            .lines()
            .find(|line| line.starts_with("Contents:"))
            .unwrap_or_else(|| panic!("{TUTORIAL} has no contents line"));
        for (number, title) in &headings {
            assert!(
                contents.contains(&format!("[{number}. {title}]")),
                "{TUTORIAL} contents line does not link section {number}"
            );
        }

        let blocks = parse_page(TUTORIAL, &page).expect("the tutorial parses");
        let commands: Vec<String> = blocks
            .iter()
            .flat_map(|block| &block.steps)
            .map(|step| step.argv[1..].join(" "))
            .collect();
        for verb in [
            "init --no-hooks",
            "find",
            "refs",
            "read",
            "impact",
            "tests",
            "map",
        ] {
            assert!(
                commands.iter().any(|command| command.starts_with(verb)),
                "{TUTORIAL} has no console block that runs `{verb}`"
            );
        }

        assert!(
            read_page(DOCS_INDEX).contains("(getting-started.md)"),
            "{DOCS_INDEX} does not link {TUTORIAL}"
        );
        assert!(
            read_page(LLMS_TXT).contains(TUTORIAL),
            "{LLMS_TXT} does not link {TUTORIAL}"
        );
        assert!(
            read_page(README).contains(TUTORIAL),
            "{README} does not link {TUTORIAL}"
        );
    })
}

#[test]
fn documented_commands_ac_3_every_console_block_matches_the_binary() {
    crate::test_process::run_test(None, || {
        for page in executed_pages() {
            run_page(&page).unwrap_or_else(|failure| panic!("{failure}"));
        }
    })
}

#[test]
fn documented_commands_ac_4_a_run_writes_only_inside_its_sandbox() {
    crate::test_process::run_test(None, || {
        let before = checkout_status();
        let sandbox = run_page(README)
            .unwrap_or_else(|failure| panic!("{failure}"))
            .expect("the README has a console block");
        let after = checkout_status();
        assert_eq!(
            before, after,
            "a documented run changed the checkout's Git status"
        );
        assert!(
            sandbox.registry().starts_with(&sandbox.base),
            "the registry written by init is outside the sandbox"
        );
        assert!(
            sandbox.registry().exists(),
            "init wrote no registry inside the sandbox"
        );
    })
}

#[test]
fn documented_commands_ac_4_each_inherited_variable_is_removed() {
    crate::test_process::run_test(None, || {
        let sandbox = Sandbox::new("env");
        let mut removed = std::collections::BTreeSet::new();
        let mut kept = std::collections::BTreeSet::new();
        for (name, value) in sandbox.command(&[]).get_envs() {
            if value.is_none() {
                removed.insert(name.to_os_string());
            } else {
                kept.insert(name.to_os_string());
            }
        }
        for (name, _) in env::vars_os() {
            let Some(name_as_text) = name.to_str() else {
                continue;
            };
            let inherited = name_as_text.starts_with("GIT_")
                || (name_as_text.starts_with("SCOUT_")
                    && name_as_text != "SCOUT_REGISTRY"
                    && name_as_text != "SCOUT_CONTENT_DB");
            if inherited {
                assert!(
                    removed.contains(&name),
                    "{name_as_text} is not removed from a sandbox command"
                );
            }
        }
        for name in ["SCOUT_REGISTRY", "SCOUT_CONTENT_DB"] {
            assert!(
                kept.contains(std::ffi::OsStr::new(name)),
                "{name} is not set for a sandbox command"
            );
        }
    })
}

#[test]
fn documented_commands_ac_5_a_changed_output_fails_with_the_page_and_line() {
    crate::test_process::run_test(None, || {
        let text = read_page(README);
        let documented = "Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)";
        assert!(text.contains(documented), "{README} lost its refs example");
        let changed = text.replace(
            documented,
            "Shop.Data.IOrderRepository  (interface)  9 inbound (showing 9)",
        );
        let refs_line = text
            .lines()
            .position(|line| line == "$ devscout refs IOrderRepository")
            .map(|index| index + 1)
            .expect("the README documents `refs IOrderRepository`");
        let failure = run_page_text(README, &changed).expect_err("the changed line must fail");
        assert!(
            failure.contains(README),
            "the failure does not name the page: {failure}"
        );
        assert!(
            failure.contains(&format!("{README}:{refs_line}:")),
            "the failure does not name the command line: {failure}"
        );
        assert!(
            failure.contains("9 inbound (showing 9)"),
            "the failure does not show the expected lines: {failure}"
        );
        assert!(
            failure.contains("4 inbound (showing 4)"),
            "the failure does not show the actual output: {failure}"
        );

        let page = "status.md";
        let text =
            "```console\n$ devscout init --no-hooks\n...\n$ devscout find Order\n? 7\n...\n```\n";
        let failure = run_page_text(page, text).expect_err("a wrong declared status must fail");
        assert!(
            failure.contains("exited with status") && failure.contains("declares 7"),
            "the failure does not compare the statuses: {failure}"
        );
    })
}

#[test]
fn documented_commands_ac_6_elision_and_status_lines() {
    crate::test_process::run_test(None, || {
        let lines = |text: &[&str]| text.iter().map(|line| line.to_string()).collect::<Vec<_>>();

        assert!(line_matches("before ... after", "before middle after"));
        assert!(line_matches("before ... after", "before  after"));
        assert!(!line_matches("before ... after", "before middle"));
        assert!(line_matches("only ...", "only one"));
        assert!(!line_matches("only ...", "start one"));

        assert!(lines_match(&lines(&["..."]), &lines(&[])));
        assert!(lines_match(&lines(&["..."]), &lines(&["a", "b"])));
        assert!(lines_match(&lines(&["a", "...", "z"]), &lines(&["a", "z"])));
        assert!(lines_match(
            &lines(&["a", "...", "z"]),
            &lines(&["a", "q", "z"])
        ));
        assert!(!lines_match(
            &lines(&["a", "...", "z"]),
            &lines(&["a", "q"])
        ));

        let page = "status.md";
        let text =
            "```console\n$ devscout init --no-hooks\n...\n$ devscout refs Cart\n? 1\n...\n```\n";
        run_page_text(page, text)
            .expect("a declared status of 1 must match an ambiguous refs answer");
        let text =
            "```console\n$ devscout init --no-hooks\n...\n$ devscout refs Cart\n? 2\n...\n```\n";
        let failure = run_page_text(page, text).expect_err("a declared status of 2 must fail");
        assert!(failure.contains("declares 2"), "{failure}");
    })
}

#[test]
fn status_diagnostic_ac_1_a_status_mismatch_shows_the_expected_lines_and_the_actual_output() {
    crate::test_process::run_test(None, || {
        let page = "status.md";
        let expected = "EXPECTED_SENTINEL";
        let text = format!("```console\n$ devscout help\n? 7\n{expected}\n```\n");
        let failure = run_page_text(page, &text).expect_err("a wrong declared status must fail");
        let sandbox = Sandbox::new("probe");
        let (actual, status) = sandbox.run(&step_of(&["help"]));
        assert_eq!(status, 0, "`devscout help` must succeed in a fresh sandbox");
        assert!(
            !actual.is_empty(),
            "`devscout help` must print its help text"
        );
        assert!(
            failure.contains(&format!("{page}:2: `devscout help`")),
            "the failure does not name the page and the command line: {failure}"
        );
        assert!(
            failure.contains("exited with status 0"),
            "the failure does not state the actual status: {failure}"
        );
        assert!(
            failure.contains("declares 7"),
            "the failure does not state the declared status: {failure}"
        );
        assert!(
            failure.contains(&format!("expected:\n{expected}\n")),
            "the failure does not show the expected lines: {failure}"
        );
        assert!(
            failure.contains(&format!("actual:\n{actual}")),
            "the failure does not show the complete actual output: {failure}"
        );
    })
}

#[test]
fn status_diagnostic_ac_2_both_mismatch_kinds_share_one_body() {
    crate::test_process::run_test(None, || {
        let page = "status.md";
        let step = Step {
            line: 12,
            argv: vec![
                "devscout".to_string(),
                "refs".to_string(),
                "Cart".to_string(),
            ],
            status: 0,
            expected: vec!["one line".to_string(), "...".to_string()],
        };
        let actual = "another line\n";
        let status_failure = compare(page, &step, actual, 3).expect_err("a wrong status must fail");
        let output_failure =
            compare(page, &step, actual, 0).expect_err("a changed output must fail");
        let status_head = status_failure
            .split_once('\n')
            .expect("a status failure has more than one line")
            .0;
        let output_head = output_failure
            .split_once('\n')
            .expect("an output failure has more than one line")
            .0;
        assert!(
            status_head.contains("exited with status 3") && status_head.contains("declares 0"),
            "the status failure does not keep its own first line: {status_failure}"
        );
        let status_body = status_failure
            .strip_prefix(status_head)
            .expect("the first line starts the failure");
        let output_body = output_failure
            .strip_prefix(output_head)
            .expect("the first line starts the failure");
        assert_eq!(
            status_body, output_body,
            "the two mismatch kinds print different bodies"
        );
    })
}

#[test]
fn status_diagnostic_ac_3_an_empty_section_shows_a_marker() {
    crate::test_process::run_test(None, || {
        let page = "status.md";
        let step = Step {
            line: 4,
            argv: vec!["devscout".to_string(), "help".to_string()],
            status: 0,
            expected: Vec::new(),
        };
        let failure =
            compare(page, &step, "some output\n", 0).expect_err("unexpected output must fail");
        assert!(
            failure.contains("expected:\n(no lines)\nactual:\nsome output\n"),
            "an empty expected section does not show the marker: {failure}"
        );

        let step = Step {
            expected: vec!["a line".to_string()],
            ..step
        };
        let failure = compare(page, &step, "", 0).expect_err("missing output must fail");
        assert!(
            failure.contains("expected:\na line\nactual:\n(no lines)"),
            "an empty actual section does not show the marker: {failure}"
        );

        let failure = compare(page, &step, "\n", 0).expect_err("a missing line must fail");
        assert!(
            !failure.contains("(no lines)"),
            "one blank line is confused with an empty section: {failure}"
        );
        assert!(
            failure.ends_with("actual:\n\n"),
            "one blank line does not print as a blank line: {failure}"
        );
    })
}

#[test]
fn documented_commands_ac_7_one_block_per_unrunnable_form() {
    crate::test_process::run_test(None, || {
        let page = "forms.md";
        let forms: [(&str, &str); 9] = [
            (
                "non-blank line before the first command",
                "```console\nprose first\n$ devscout find Order\n```\n",
            ),
            (
                "first word is not devscout",
                "```console\n$ echo hello\n```\n",
            ),
            (
                "unclosed quote",
                "```console\n$ devscout find \"Order\n```\n",
            ),
            (
                "backtick or shell character",
                "```console\n$ devscout find Order | cat\n```\n",
            ),
            ("backtick", "```console\n$ devscout find `Order`\n```\n"),
            (
                "status that is not one integer",
                "```console\n$ devscout find Order\n? many\n```\n",
            ),
            (
                "info string with a word after console",
                "```console title\n$ devscout find Order\n```\n",
            ),
            (
                "indented console fence",
                "  ```console\n$ devscout find Order\n  ```\n",
            ),
            (
                "unclosed console fence",
                "```console\n$ devscout find Order\n",
            ),
        ];
        for (what, text) in forms {
            let failure = parse_page(page, text)
                .err()
                .unwrap_or_else(|| panic!("the form `{what}` was accepted"))
                .message();
            assert!(
                failure.contains(page),
                "the refusal does not name the page: {failure}"
            );
            assert!(
                failure.contains(':'),
                "the refusal does not name the line: {failure}"
            );
        }

        for character in SHELL_CHARS {
            let text = format!("```console\n$ devscout find Order{character}\n```\n");
            let failure = parse_page(page, &text)
                .err()
                .unwrap_or_else(|| panic!("the character {character:?} was accepted"))
                .message();
            assert!(
                failure.contains(page),
                "the refusal does not name the page: {failure}"
            );
        }

        let quoted = "```console\n$ devscout refs 'src/lib.rs#carts::Cart'\n```\n";
        let blocks = parse_page(page, quoted).expect("single quotes keep their text as written");
        assert_eq!(
            blocks[0].steps[0].argv,
            ["devscout", "refs", "src/lib.rs#carts::Cart"]
                .map(str::to_string)
                .to_vec()
        );
    })
}

#[test]
fn documented_commands_ac_8_the_quickstart_runs_on_the_sample() {
    crate::test_process::run_test(None, || {
        let text = read_page(README);
        let lines: Vec<&str> = text.lines().collect();
        let fence = lines
            .iter()
            .position(|line| line.trim_start().starts_with("```console"));
        let fence = fence.unwrap_or_else(|| panic!("{README} has no console block"));
        let before = lines[..fence].join("\n");
        let paragraph = before.rsplit("\n\n").next().unwrap_or_default().to_string();
        assert!(
            paragraph.contains(SAMPLE_DIR),
            "the sentence before the quickstart does not name {SAMPLE_DIR}/"
        );
        assert!(
            paragraph.contains(TUTORIAL),
            "the sentence before the quickstart does not link the tutorial"
        );

        let blocks = parse_page(README, &text).expect("the README parses");
        let quickstart = &blocks
            .first()
            .expect("the README has a console block")
            .steps;
        let commands: Vec<String> = quickstart
            .iter()
            .map(|step| step.argv[1..].join(" "))
            .collect();
        assert_eq!(
            commands,
            [
                "init --no-hooks",
                "refs IOrderRepository",
                "impact src/OrderRepository.cs --hops 2"
            ],
            "the README quickstart runs other commands than the three it documents"
        );
    })
}

/// Text before the fence catches assertions that count lines from the block
/// instead of from the page.
fn prefix_page(newline: &str, lines: &[&str]) -> String {
    let mut text =
        format!("# Prefix page{newline}{newline}Intro text.{newline}{newline}```console{newline}");
    for line in lines {
        text.push_str(line);
        text.push_str(newline);
    }
    text.push_str(&format!("```{newline}"));
    text
}

#[test]
fn console_prefix_ac_1_leading_blanks_preserve_command() {
    crate::test_process::run_test(None, || {
        let page = "prefix.md";
        let body = [
            "$ devscout refs 'src/lib.rs#carts::Cart'",
            "? 2",
            "src/lib.rs#carts::Cart  (struct)  2 inbound (showing 2)",
        ];
        let prefixes: Vec<Vec<&str>> = vec![vec![], vec![""], vec!["", "   ", "\t", "\u{2003}"]];
        for newline in ["\n", "\r\n"] {
            for prefix in &prefixes {
                let mut lines = prefix.clone();
                lines.extend(&body);
                let text = prefix_page(newline, &lines);
                let blocks = parse_page(page, &text).unwrap_or_else(|refusal| {
                    panic!("{newline:?} {prefix:?}: {}", refusal.message())
                });
                assert_eq!(blocks.len(), 1, "{newline:?} {prefix:?}");
                assert_eq!(blocks[0].fence_line, 5, "{newline:?} {prefix:?}");
                let steps = &blocks[0].steps;
                assert_eq!(steps.len(), 1, "{newline:?} {prefix:?}");
                assert_eq!(steps[0].line, 6 + prefix.len(), "{newline:?} {prefix:?}");
                assert_eq!(
                    steps[0].argv,
                    ["devscout", "refs", "src/lib.rs#carts::Cart"]
                        .map(str::to_string)
                        .to_vec()
                );
                assert_eq!(steps[0].status, 2);
                assert_eq!(
                    steps[0].expected,
                    ["src/lib.rs#carts::Cart  (struct)  2 inbound (showing 2)"]
                );
            }
        }
    })
}

#[test]
fn console_prefix_ac_2_leading_content_keeps_exact_refusal() {
    crate::test_process::run_test(None, || {
        let page = "prefix.md";
        let offending = [
            "prose first",
            "$devscout find Order",
            " $ devscout find Order",
            "? 1",
            " \t x",
        ];
        let prefixes: Vec<Vec<&str>> = vec![vec![], vec!["", "   ", "\u{2003}"]];
        for prefix in &prefixes {
            for text in offending {
                let mut lines = prefix.clone();
                lines.push(text);
                lines.push("$ devscout find Order");
                let failure = parse_page(page, &prefix_page("\n", &lines))
                    .expect_err("leading content must stay refused")
                    .message();
                assert!(
                    failure.contains(&format!("{page}:{}:", 6 + prefix.len())),
                    "{text:?} {prefix:?}: {failure}"
                );
                assert!(
                    failure.contains("a non-blank line before the first `$ ` line of the block"),
                    "{text:?} {prefix:?}: {failure}"
                );
            }
        }
    })
}

#[test]
fn console_prefix_ac_3_multiple_commands_keep_output_and_locations() {
    crate::test_process::run_test(None, || {
        let page = "prefix.md";
        let lines = [
            "",
            "$ devscout init --no-hooks",
            "indexed 3 files",
            "",
            "   ",
            "done",
            "",
            "  ",
            "$ devscout refs Cart",
            "? 1",
            "one",
            "",
            "two",
            "",
            "",
        ];
        let blocks = parse_page(page, &prefix_page("\n", &lines)).expect("a blank prefix parses");
        assert_eq!(blocks.len(), 1);
        let steps = &blocks[0].steps;
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].line, 7);
        assert_eq!(
            steps[0].argv,
            ["devscout", "init", "--no-hooks"]
                .map(str::to_string)
                .to_vec()
        );
        assert_eq!(steps[0].status, 0);
        assert_eq!(steps[0].expected, ["indexed 3 files", "", "   ", "done"]);
        assert_eq!(steps[1].line, 14);
        assert_eq!(
            steps[1].argv,
            ["devscout", "refs", "Cart"].map(str::to_string).to_vec()
        );
        assert_eq!(steps[1].status, 1);
        assert_eq!(steps[1].expected, ["one", "", "two"]);
    })
}

#[test]
fn console_prefix_ac_3_later_errors_keep_physical_lines() {
    crate::test_process::run_test(None, || {
        let page = "later.md";
        let cases: Vec<(&[&str], usize, &str)> = vec![
            (
                &[
                    "",
                    "$ devscout init --no-hooks",
                    "ok",
                    "$ devscout find \"Order",
                ],
                9,
                "a command with an unclosed quote",
            ),
            (
                &["", "  ", "$ devscout init --no-hooks", "ok", "$ echo hello"],
                10,
                "a command whose first word is not `devscout`",
            ),
            (
                &[
                    "",
                    "$ devscout init --no-hooks",
                    "ok",
                    "$ devscout refs Cart",
                    "? many",
                ],
                10,
                "a status line whose value is not one integer",
            ),
        ];
        for (lines, line, reason) in cases {
            let failure = parse_page(page, &prefix_page("\n", lines))
                .expect_err("a malformed later line must stay refused")
                .message();
            assert!(failure.contains(&format!("{page}:{line}:")), "{failure}");
            assert!(failure.contains(reason), "{failure}");
            assert!(
                !failure.contains("a non-blank line before the first `$ ` line of the block"),
                "{failure}"
            );
        }

        let opener = [
            "",
            "$ devscout init --no-hooks",
            "ok",
            "$devscout find Order",
        ];
        let blocks = parse_page(page, &prefix_page("\n", &opener))
            .expect("an opener without the space stays output");
        assert_eq!(blocks[0].steps.len(), 1);
        assert_eq!(blocks[0].steps[0].expected, ["ok", "$devscout find Order"]);
    })
}

/// The variable a parent run gives its child to name the folder the child
/// writes into. It starts with `SCOUT_`, so the runner also removes it from
/// every start and the parent can prove that.
const RUNNER_CHILD_ROOT: &str = "SCOUT_RUNNER_ENV_ROOT";
const RUNNER_CHILD_SENTINEL: &str = "SCOUT_REVIEW_SENTINEL";

/// The last value a start carries for `name`: `None` when neither the builder
/// nor the helper mentions the name, `Some(None)` when the start removes it,
/// and `Some(Some(value))` when the start sets it.
fn last_env<'a>(
    envs: impl Iterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
    name: &OsStr,
) -> Option<Option<&'a OsStr>> {
    envs.filter(|(key, _)| *key == name)
        .last()
        .map(|(_, value)| value)
}

#[cfg(unix)]
fn non_utf8_scout_name() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(b"SCOUT_\xff".to_vec())
}

/// A fresh folder the parent gives the child test, with no earlier run in it.
fn runner_child_root(label: &str) -> test_process::TestPath {
    let base = test_process::fresh_dir(&format!("devscout-runner-env-{label}"));
    base.canonicalize().expect("canonicalize the child root")
}

/// Starts one child test of this binary again, with the inherited `SCOUT_`
/// names that the runner must remove.
fn start_runner_child(test_name: &str, base: &Path) -> Output {
    let mut command =
        test_process::clean_command(std::env::current_exe().expect("test executable"));
    command
        .args([test_name, "--exact", "--nocapture", "--test-threads=1"])
        .env(RUNNER_CHILD_ROOT, base)
        .env(RUNNER_CHILD_SENTINEL, "1")
        .stdin(Stdio::null());
    #[cfg(unix)]
    command.env(non_utf8_scout_name(), "1");
    command.output().expect("start the child test")
}

#[test]
fn runner_scout_env_ac_1_the_git_builder_removes_each_inherited_scout_name() {
    crate::test_process::run_test(None, || {
        let mut vars: Vec<(OsString, OsString)> = vec![
            ("SCOUT_REVIEW_SENTINEL".into(), "1".into()),
            ("SCOUT_REGISTRY".into(), "/decoy/repos.json".into()),
            ("SCOUT_CONTENT_DB".into(), "/decoy/content.db".into()),
            ("SCOUT_EXPERIMENTAL".into(), "1".into()),
            ("XSCOUT_A".into(), "1".into()),
            ("scout_a".into(), "1".into()),
            ("GIT_DIR".into(), "/decoy/.git".into()),
        ];
        #[cfg(unix)]
        let binary_name = {
            let name = non_utf8_scout_name();
            vars.push((name.clone(), "1".into()));
            name
        };

        let command = git_command_from(&vars);
        for name in [
            "SCOUT_REVIEW_SENTINEL",
            "SCOUT_REGISTRY",
            "SCOUT_CONTENT_DB",
            "SCOUT_EXPERIMENTAL",
            "GIT_DIR",
        ] {
            assert_eq!(
                last_env(command.get_envs(), OsStr::new(name)),
                Some(None),
                "{name} is not removed"
            );
        }
        #[cfg(unix)]
        assert_eq!(
            last_env(command.get_envs(), &binary_name),
            Some(None),
            "a non-utf-8 SCOUT_ name is not removed"
        );
        assert_eq!(
            last_env(command.get_envs(), OsStr::new("XSCOUT_A")),
            None,
            "XSCOUT_A reaches the start"
        );
        // Windows gives `scout_a` and `SCOUT_A` one variable, so both must go.
        assert_eq!(
            last_env(command.get_envs(), OsStr::new("scout_a")),
            cfg!(windows).then_some(None),
            "scout_a follows the native name rules"
        );
        for (name, value) in [
            ("GIT_AUTHOR_NAME", test_process::FIXTURE_NAME),
            ("GIT_AUTHOR_EMAIL", test_process::FIXTURE_EMAIL),
            ("GIT_COMMITTER_NAME", test_process::FIXTURE_NAME),
            ("GIT_COMMITTER_EMAIL", test_process::FIXTURE_EMAIL),
        ] {
            assert_eq!(
                last_env(command.get_envs(), OsStr::new(name)),
                Some(Some(OsStr::new(value))),
                "{name} carries the wrong value"
            );
        }
    })
}

#[test]
fn runner_scout_env_ac_3_a_spawned_git_process_holds_no_scout_name() {
    crate::test_process::run_test(None, || {
        let base = runner_child_root("git");
        let output = start_runner_child("runner_scout_env_ac_3_child", &base);

        assert!(
            output.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let file = base.join("git-env");
        assert!(file.exists(), "the child wrote no Git environment");
        let bytes = fs::read(&file).expect("read the Git environment");
        for line in bytes.split(|byte| *byte == b'\n') {
            assert!(
                !line.starts_with(b"SCOUT_"),
                "the Git process holds an inherited SCOUT_ name: {}",
                String::from_utf8_lossy(line)
            );
        }
    })
}

#[test]
fn runner_scout_env_ac_3_child() {
    crate::test_process::run_test(None, || {
        let Some(root) = env::var_os(RUNNER_CHILD_ROOT) else {
            return;
        };
        assert!(
            env::var_os(RUNNER_CHILD_SENTINEL).is_some(),
            "the child holds no inherited sentinel"
        );
        let base = PathBuf::from(root);
        let output = git_output(&base, &["-c", "alias.dumpenv=!env", "dumpenv"]);
        assert!(
            output.status.success(),
            "git alias failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        fs::write(base.join("git-env"), &output.stdout).expect("write the Git environment");
    })
}

#[test]
fn runner_scout_env_ac_4_the_devscout_start_keeps_its_sandbox_values() {
    crate::test_process::run_test(None, || {
        let base = runner_child_root("devscout");
        let output = start_runner_child("runner_scout_env_ac_4_child", &base);

        assert!(
            output.status.success(),
            "the child failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            base.join("devscout-env").exists(),
            "the child wrote no environment marker"
        );
    })
}

#[test]
fn runner_scout_env_ac_4_child() {
    crate::test_process::run_test(None, || {
        let Some(root) = env::var_os(RUNNER_CHILD_ROOT) else {
            return;
        };
        assert!(
            env::var_os(RUNNER_CHILD_SENTINEL).is_some(),
            "the child holds no inherited sentinel"
        );
        let sandbox = Sandbox::new("env-child");
        let command = sandbox.command(&[]);
        assert_eq!(
            last_env(command.get_envs(), OsStr::new(RUNNER_CHILD_SENTINEL)),
            Some(None),
            "the sentinel is not removed"
        );
        #[cfg(unix)]
        assert_eq!(
            last_env(command.get_envs(), &non_utf8_scout_name()),
            Some(None),
            "a non-utf-8 SCOUT_ name is not removed"
        );
        let registry = sandbox.registry();
        let content_db = sandbox.home.join("content.db");
        for (name, value) in [
            ("HOME", sandbox.home.as_os_str()),
            ("SCOUT_REGISTRY", registry.as_os_str()),
            ("SCOUT_CONTENT_DB", content_db.as_os_str()),
        ] {
            assert_eq!(
                last_env(command.get_envs(), OsStr::new(name)),
                Some(Some(value)),
                "{name} carries the wrong value"
            );
        }
        fs::write(PathBuf::from(root).join("devscout-env"), "ok").expect("write the marker");
    })
}

const CONTAINER_TRANSCRIPT: &str = "$ devscout init --no-hooks\n...\n$ devscout refs IOrderRepository\nShop.Data.IOrderRepository  (interface)  4 inbound (showing 4)\n...\n";

fn container_page(start: &str, prefix: &str, body: &str, fence: &str, close: &str) -> String {
    let mut text = format!("{start}{fence}console\n");
    for line in body.lines() {
        text.push_str(&format!("{prefix}{line}\n"));
    }
    text.push_str(&format!("{prefix}{close}\n"));
    text
}

fn list_containers() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for marker in ["1.", "1)", "12.", "12)", "-", "+", "*"] {
        for spaces in [1, 2] {
            let item = format!("{marker}{}", " ".repeat(spaces));
            let prefix = " ".repeat(item.len());
            rows.push((item.clone(), prefix.clone()));
            rows.push((format!("{item}Paragraph.\n\n{prefix}"), prefix));
        }
    }
    rows
}

fn assert_container_execution(text: &str) {
    let blocks = parse_page("containers.md", text).expect("supported container parses");
    assert!(!blocks.is_empty());
    assert!(blocks.iter().all(|block| !block.steps.is_empty()));
    let sandbox = run_page_text("containers.md", text).expect("checked commands execute");
    assert!(sandbox.registry().exists(), "init must create the registry");
    let wrong = text.replace(
        "Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)",
        "WRONG OUTPUT MUST FAIL",
    );
    assert_ne!(wrong, text, "a checked output line must be present");
    let failure = run_page_text("containers.md", &wrong).expect_err("wrong output fails");
    assert!(failure.contains("expected:"), "{failure}");
    assert!(failure.contains("actual:"), "{failure}");
    assert!(failure.contains("WRONG OUTPUT MUST FAIL"), "{failure}");
}

#[test]
fn console_containers_ac_1_non_console_closes_resume_execution() {
    crate::test_process::run_test(None, || {
        let mut rows = list_containers();
        rows.extend(["> ", "> > ", ">> ", "> > > ", ">>> "].map(|p| (p.into(), p.into())));
        assert!(!rows.is_empty());
        for (start, prefix) in rows {
            let ignored = format!("{start}```sh\n{prefix}not executable\n```\n{prefix}```\n");
            let text = format!(
                "{ignored}{}",
                container_page("", "", CONTAINER_TRANSCRIPT, "```", "```")
            );
            assert_eq!(parse_page("containers.md", &text).unwrap().len(), 1);
            assert_container_execution(&text);
        }
    })
}

#[test]
fn console_containers_ac_2_single_quote_executes_and_checks_output() {
    crate::test_process::run_test(None, || {
        let text = container_page("> ", "> ", CONTAINER_TRANSCRIPT, "```", "```");
        assert_eq!(
            parse_page("containers.md", &text).unwrap()[0].steps[0].line,
            2
        );
        assert_container_execution(&text);
    })
}

#[test]
fn console_containers_ac_3_nested_quote_spellings_execute() {
    crate::test_process::run_test(None, || {
        for prefix in ["> > ", ">> ", "> > > ", ">>> "] {
            assert_container_execution(&container_page(
                prefix,
                prefix,
                CONTAINER_TRANSCRIPT,
                "```",
                "```",
            ));
        }
    })
}

#[test]
fn console_containers_ac_4_list_markers_and_layouts_execute() {
    crate::test_process::run_test(None, || {
        let rows = list_containers();
        assert_eq!(rows.len(), 28);
        for (start, prefix) in rows {
            assert_container_execution(&container_page(
                &start,
                &prefix,
                CONTAINER_TRANSCRIPT,
                "```",
                "```",
            ));
        }
    })
}

#[test]
fn console_containers_ac_4_siblings_and_top_level_blocks_stay_separate() {
    crate::test_process::run_test(None, || {
        let text = format!("{}{}{}",
            container_page("1. ", "   ", CONTAINER_TRANSCRIPT, "```", "```"),
            container_page("2) Paragraph.\n\n   ", "   ", "$ devscout refs IOrderRepository\nShop.Data.IOrderRepository  (interface)  4 inbound (showing 4)\n...\n", "~~~", "~~~"),
            container_page("", "", "$ devscout refs IOrderRepository\nShop.Data.IOrderRepository  (interface)  4 inbound (showing 4)\n...\n", "```", "```"));
        let blocks = parse_page("siblings.md", &text).unwrap();
        assert_eq!(
            blocks.iter().map(|b| b.steps.len()).collect::<Vec<_>>(),
            [2, 1, 1]
        );
        assert_container_execution(&text);
        let checked = "Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)";
        let positions: Vec<_> = text
            .match_indices(checked)
            .map(|(offset, _)| offset)
            .collect();
        assert_eq!(positions.len(), 3);
        for offset in positions {
            let mut wrong = text.clone();
            wrong.replace_range(offset..offset + checked.len(), "WRONG SIBLING OUTPUT");
            let error = run_page_text("siblings.md", &wrong).unwrap_err();
            assert!(error.contains("WRONG SIBLING OUTPUT"), "{error}");
            assert!(error.contains("actual:"), "{error}");
        }
    })
}

#[test]
fn console_containers_ac_5_payload_and_physical_lines_survive_structure() {
    crate::test_process::run_test(None, || {
        for (start, prefix) in [("> > ", "> > "), ("12) Paragraph.\n\n    ", "    ")] {
            for fence in ["```", "~~~"] {
                for newline in ["\n", "\r\n"] {
                    let body = "\n$ devscout refs 'a > b'\n? 1\n  indented\n\n   \n> literal\n...\na...z\n$ devscout help\n...\n";
                    let close = format!("{fence}{}  ", &fence[..1]);
                    let text =
                        container_page(start, prefix, body, fence, &close).replace('\n', newline);
                    let blocks = parse_page("payload.md", &text).unwrap();
                    let opening = start.lines().count();
                    assert_eq!(blocks[0].steps[0].line, opening + 2);
                    assert_eq!(blocks[0].steps[0].argv, ["devscout", "refs", "a > b"]);
                    assert_eq!(blocks[0].steps[0].status, 1);
                    assert_eq!(
                        blocks[0].steps[0].expected,
                        ["  indented", "", "   ", "> literal", "...", "a...z"]
                    );
                    assert_eq!(blocks[0].steps[1].line, opening + 10);
                    let good = container_page(start, prefix, CONTAINER_TRANSCRIPT, fence, &close)
                        .replace('\n', newline);
                    assert_container_execution(&good);
                    let status = container_page(
                        start,
                        prefix,
                        "$ devscout init --no-hooks\n...\n$ devscout refs Cart\n? 1\n...\n",
                        fence,
                        &close,
                    )
                    .replace('\n', newline);
                    run_page_text("status-container.md", &status).unwrap();
                    let wrong = status.replace("? 1", "? 2");
                    let error = run_page_text("status-container.md", &wrong).unwrap_err();
                    assert!(error.contains("declares 2"), "{error}");
                    assert!(
                        error.contains(&format!("status-container.md:{}:", opening + 3)),
                        "{error}"
                    );
                }
            }
        }
    })
}

#[test]
fn console_containers_ac_5_errors_keep_original_page_and_line() {
    crate::test_process::run_test(None, || {
        for (start, prefix) in [("> ", "> "), ("1. Paragraph.\n\n   ", "   ")] {
            let before = format!("{start}```sh\n{prefix}ignored\n{prefix}```\n");
            for (body, offset, expected) in [
                (
                    "\n$ devscout help\nWRONG OUTPUT MUST FAIL\n",
                    2,
                    "expected:",
                ),
                ("\n$ devscout 'unterminated\n", 2, "quote"),
                ("\n$ devscout help\n? invalid\n", 3, "integer"),
            ] {
                let next_start = if prefix.starts_with('>') {
                    prefix
                } else {
                    "2. "
                };
                let text = format!(
                    "{before}{}",
                    container_page(next_start, prefix, body, "```", "```")
                );
                let opening = before.lines().count() + 1;
                let failure = run_page_text("physical.md", &text).unwrap_err();
                assert!(
                    failure.contains(&format!("physical.md:{}:", opening + offset)),
                    "{failure}"
                );
                assert!(failure.contains(expected), "{failure}");
            }
        }
    })
}

#[test]
fn console_containers_ac_5_wrong_close_is_payload_until_matching_close() {
    crate::test_process::run_test(None, || {
        for (start, prefix, wrong) in [("> ", "> ", ">> ```"), ("1. ", "   ", "  ```")] {
            let text = format!("{start}```console\n{prefix}$ devscout help\n{wrong}\n{prefix}~~~\n{prefix}``\n{prefix}````  \n");
            let blocks = parse_page("close.md", &text).unwrap();
            assert_eq!(blocks[0].steps[0].expected.len(), 3);
        }
    })
}

#[test]
fn console_containers_ac_6_unreadable_containers_fail_closed() {
    crate::test_process::run_test(None, || {
        let rows = [
            ("> ```console\n$ devscout help\n> ```\n", 2),
            ("1. ```console\n  $ devscout help\n   ```\n", 2),
            ("> ```console\n> $ devscout help\n>> ```\n", 1),
            ("1. ```console\n   $ devscout help\n  ```\n", 1),
            ("> ```console\n> $ devscout help\n> ~~~\n", 1),
            ("1. ```console\n   $ devscout help\n   ~~~\n", 1),
            ("> ````console\n> $ devscout help\n> ```\n", 1),
            ("1. ````console\n   $ devscout help\n   ```\n", 1),
            ("> ```console\n> $ devscout help\n", 1),
            ("1. ```console\n   $ devscout help\n", 1),
            (
                "1. Paragraph.\n\n  ```console\n  $ devscout help\n  ```\n",
                3,
            ),
            ("   ```console\n   $ devscout help\n   ```\n", 1),
        ];
        for (text, line) in rows {
            let error = run_page_text("refused.md", text).unwrap_err();
            assert!(error.contains("unreadable console declaration"), "{error}");
            assert!(error.contains(&format!("refused.md:{line}:")), "{error}");
        }
        let text = "```console\n$ devscout help\nWRONG OUTPUT MUST FAIL\n```\n> ```console\n> $ devscout help\n";
        let error = run_page_text("atomic-page.md", text).unwrap_err();
        assert!(error.contains("unreadable console declaration"), "{error}");
        assert!(
            !error.contains("actual:"),
            "page must parse before any command runs"
        );
    })
}

#[test]
fn console_containers_ac_1_tilde_non_console_context_and_marker_length() {
    crate::test_process::run_test(None, || {
        for (start, prefix) in [("> ", "> "), ("1. Paragraph.\n\n   ", "   ")] {
            let ignored = format!(
                "{start}~~~~sh\n{prefix}ignored\n{prefix}~~~\n{prefix}````\n{prefix}~~~~~  \n"
            );
            let text = format!(
                "{ignored}{}",
                container_page("", "", CONTAINER_TRANSCRIPT, "~~~", "~~~")
            );
            assert_container_execution(&text);
        }
    })
}

#[test]
fn console_containers_ac_6_specific_command_and_info_refusals_remain() {
    crate::test_process::run_test(None, || {
        for (start, prefix) in [("> ", "> "), ("1. ", "   ")] {
            for (body, reason) in [
                ("$ echo hello\n", "first word"),
                ("$ devscout help | cat\n", "shell character"),
                ("$ devscout help\n? invalid\n", "integer"),
            ] {
                let error = run_page_text(
                    "specific.md",
                    &container_page(start, prefix, body, "```", "```"),
                )
                .unwrap_err();
                assert!(error.contains(reason), "{error}");
            }
            let text = container_page(start, prefix, "$ devscout help\n...\n", "```", "```")
                .replacen("console", "console title", 1);
            let error = run_page_text("specific.md", &text).unwrap_err();
            assert!(error.contains("word after `console`"), "{error}");
        }
    })
}

#[test]
fn console_containers_ac_6_top_level_close_keeps_existing_layout_tolerance() {
    crate::test_process::run_test(None, || {
        let blocks = parse_page("top.md", "```console\n$ devscout help\n...\n  ```  \n").unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].steps[0].line, 2);
    })
}
