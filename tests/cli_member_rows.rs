//! Integration coverage for member rows on C# owners.
//!
//! A member row needs two facts about its edge: the recorded member equals the
//! queried name, and the edge's line carries that name as a whole token. A C#
//! line that reads two members of one type therefore answers one row per
//! member, and an identifier spelled like the member adds no row of its own.
//!
//! Every test here goes through the COMPILED BINARY as a subprocess against a
//! graph the binary itself mapped, the same device `cli_bare_member.rs` uses:
//! verification reads real source lines off disk.
//!
//! SAFETY: every spawned process gets HOME, SCOUT_REGISTRY and SCOUT_CONTENT_DB
//! pointed at a fresh temp dir, so the operator's real settings and registry
//! are never read and never written.

mod test_process;

use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};

use serde_json::Value;

fn temp_dir(prefix: &str) -> test_process::TestPath {
    (test_process::fresh_dir(&format!("scout-member-rows-{prefix}")))
        .canonicalize()
        .expect("canonicalize temp dir")
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = test_process::git_command()
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git binary must be on PATH");
    assert!(status.success(), "git {args:?} failed in {}", dir.display());
}

/// An initial commit without ever invoking `git commit` -- repository policy,
/// even for a throwaway temp-dir fixture.
fn bootstrap_initial_commit(dir: &Path) {
    const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let output = test_process::git_command()
        .args(["commit-tree", EMPTY_TREE, "-m", "init"])
        .env("GIT_AUTHOR_NAME", "devscout-test")
        .env("GIT_AUTHOR_EMAIL", "devscout-test@example.com")
        .env("GIT_COMMITTER_NAME", "devscout-test")
        .env("GIT_COMMITTER_EMAIL", "devscout-test@example.com")
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("git commit-tree must run");
    assert!(
        output.status.success(),
        "git commit-tree failed: {output:?}"
    );
    let sha = String::from_utf8(output.stdout).unwrap().trim().to_string();
    run_git(dir, &["update-ref", "refs/heads/master", &sha]);
    run_git(dir, &["symbolic-ref", "HEAD", "refs/heads/master"]);
}

struct Fixture {
    root: test_process::TestPath,
    home: test_process::TestPath,
}

impl Fixture {
    fn build(prefix: &str, files: &[(&str, &str)]) -> Fixture {
        let base = temp_dir(prefix);
        let root = base.join("repo");
        let home = base.join("home");
        fs::create_dir_all(&home).expect("create home dir");
        for (rel, body) in files {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).expect("create fixture dir");
            fs::write(&path, body).expect("write fixture file");
        }
        run_git(&root, &["init", "-q", "."]);
        bootstrap_initial_commit(&root);
        let fixture = Fixture { root, home };
        let init = fixture.run(&["init", "--no-hooks", "--no-map"]);
        assert!(init.status.success(), "init failed: {init:?}");
        let map = fixture.run(&["map", "."]);
        assert!(map.status.success(), "map failed: {map:?}");
        fixture
    }

    fn run(&self, args: &[&str]) -> Output {
        test_process::devscout_command()
            .args(args)
            .current_dir(&self.root)
            .env("HOME", &self.home)
            .env("SCOUT_REGISTRY", self.home.join("repos.json"))
            .env("SCOUT_CONTENT_DB", self.home.join("content.db"))
            .output()
            .expect("devscout must run")
    }
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout is utf-8")
}

fn json_of(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

/// The `(line, occurrenceIndex)` pairs of the single member model's
/// `uses-member` table, in answer order.
fn member_rows(json: &Value) -> Vec<(u64, Option<u64>)> {
    let members = json["members"].as_array().expect("members array");
    assert_eq!(members.len(), 1, "exactly one member answers: {json}");
    members[0]["inbound"]["uses-member"]["rows"]
        .as_array()
        .expect("rows array")
        .iter()
        .map(|r| {
            (
                r["line"].as_u64().expect("line"),
                r["occurrenceIndex"].as_u64(),
            )
        })
        .collect()
}

fn member_total(json: &Value) -> u64 {
    json["members"][0]["inbound"]["uses-member"]["total"]
        .as_u64()
        .expect("total")
}

/// A source line that mentions another member of the same type sits on both
/// lines 8 and 9, so a token match alone gives it a row for `Width`. Only the
/// recorded member of each edge can tell the two reads apart.
const WIDGET: &str = "\
namespace Shapes
{
    public class Widget
    {
        public int Width { get; set; }
        public int Height { get; set; }
        public int Depth() { return 0; }
    }
}
";

const CONSUMER: &str = "\
using Shapes;

namespace Shapes
{
    public class Consumer
    {
        public int Area(Widget w) { var area = w.Width * w.Height; return area; }
        public int Local(Widget w) { var Width = w.Height; return Width; }
        public int Deep(Widget w) { var area = 0; var Width = 1; return area + Width + w.Depth(); }

        public int Edge(Widget w)
        {
            int seen = 0;
            return w.Width;
        }
    }
}
";

fn widget_fixture(prefix: &str, consumer: &'static str) -> Fixture {
    Fixture::build(
        prefix,
        &[("src/Widget.cs", WIDGET), ("src/Consumer.cs", consumer)],
    )
}

#[test]
fn member_rows_ac_1_two_members_on_one_line_give_one_row_each() {
    crate::test_process::run_test(None, || {
        let fx = widget_fixture("two-members", CONSUMER);

        let width = fx.run(&["refs", "Widget.Width", "--json"]);
        assert_eq!(width.status.code(), Some(0), "{width:?}");
        let width = json_of(&width);
        assert_eq!(
            member_rows(&width),
            vec![(7, None), (14, None)],
            "line 7 holds two member reads; each member gets the line once"
        );
        assert_eq!(member_total(&width), 2);

        let height = fx.run(&["refs", "Widget.Height", "--json"]);
        assert_eq!(height.status.code(), Some(0), "{height:?}");
        assert_eq!(member_rows(&json_of(&height)), vec![(7, None), (8, None)]);
    })
}

#[test]
fn member_rows_ac_1_read_gives_the_same_rows() {
    crate::test_process::run_test(None, || {
        let fx = widget_fixture("read-same-rows", CONSUMER);

        for seed in ["Widget.Width", "Widget.Height"] {
            let refs = json_of(&fx.run(&["refs", seed, "--json"]));
            let read = json_of(&fx.run(&["read", seed, "--json"]));
            assert_eq!(
                member_rows(&read),
                member_rows(&refs),
                "`read {seed}` answers the same rows as `refs {seed}`"
            );
        }
    })
}

#[test]
fn member_rows_ac_2_a_same_named_local_adds_no_row() {
    crate::test_process::run_test(None, || {
        let fx = widget_fixture("same-named-local", CONSUMER);

        let width = fx.run(&["refs", "Widget.Width", "--json"]);
        assert_eq!(width.status.code(), Some(0), "{width:?}");
        assert_eq!(
            member_rows(&json_of(&width)),
            vec![(7, None), (14, None)],
            "lines 8 and 9 carry `Width` but read other members of the owner"
        );

        let text = stdout_of(&fx.run(&["refs", "Widget.Width"]));
        assert!(text.contains("src/Consumer.cs:7"), "{text}");
        assert!(text.contains("src/Consumer.cs:14"), "{text}");
        assert!(!text.contains("src/Consumer.cs:8"), "{text}");
        assert!(!text.contains("src/Consumer.cs:9"), "{text}");

        let compact = stdout_of(&fx.run(&["refs", "Widget.Width", "--compact"]));
        assert!(
            compact.contains("src/Consumer.cs:7,14"),
            "the compact answer names the same two lines: {compact}"
        );

        let height = fx.run(&["refs", "Widget.Height", "--json"]);
        assert_eq!(member_rows(&json_of(&height)), vec![(7, None), (8, None)]);
        let depth = fx.run(&["refs", "Widget.Depth", "--json"]);
        assert_eq!(member_rows(&json_of(&depth)), vec![(9, None)]);
    })
}

const SIZE_TYPES: &[(&str, &str)] = &[
    (
        "src/Box.cs",
        "namespace Shapes\n{\n    public class Box\n    {\n        public int Size { get; set; }\n        public int Width { get; set; }\n    }\n}\n",
    ),
    (
        "src/Crate.cs",
        "namespace Shapes\n{\n    public class Crate\n    {\n        public int Size { get; set; }\n        public int Width { get; set; }\n    }\n}\n",
    ),
    (
        "src/Drum.cs",
        "namespace Shapes\n{\n    public class Drum\n    {\n        public int Size { get; set; }\n        public int Width { get; set; }\n    }\n}\n",
    ),
];

const SIZE_USES: (&str, &str) = (
    "src/Uses.cs",
    "\
using Shapes;

namespace Shapes
{
    public class Uses
    {
        public void Alone(Box b)
        {
            b.Size.ToString();
        }

        public void Other(Drum d)
        {
            var Size = d.Width;
        }
    }
}
",
);

const SIZE_USES_PAIR: (&str, &str) = (
    "src/Uses.cs",
    "\
using Shapes;

namespace Shapes
{
    public class Uses
    {
        public void Pair(Box b, Crate c)
        {
            b.Size.ToString();
            c.Size.ToString();
        }

        public void Other(Drum d)
        {
            var Size = d.Width;
        }
    }
}
",
);

fn size_fixture(prefix: &str, uses: (&'static str, &'static str)) -> Fixture {
    let mut files: Vec<(&str, &str)> = SIZE_TYPES.to_vec();
    files.push(uses);
    Fixture::build(prefix, &files)
}

#[test]
fn member_rows_ac_4_a_type_with_only_other_member_edges_does_not_make_the_seed_ambiguous() {
    crate::test_process::run_test(None, || {
        let fx = size_fixture("size-single", SIZE_USES);

        let out = fx.run(&["refs", "Size", "--json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let json = json_of(&out);
        assert_eq!(json["outcome"], "hit", "{json}");
        assert_eq!(json["members"][0]["id"], "Shapes.Box.Size");
        assert_eq!(member_rows(&json), vec![(9, None)]);

        let text = fx.run(&["refs", "Size"]);
        assert_eq!(text.status.code(), Some(0), "{text:?}");
        let text = stdout_of(&text);
        assert!(text.contains("Shapes.Box.Size"), "{text}");
        assert!(!text.contains("candidate"), "{text}");

        let drum = fx.run(&["refs", "Drum.Size", "--json"]);
        assert_eq!(
            drum.status.code(),
            Some(3),
            "a type whose edges all record other members answers nothing: {drum:?}"
        );
        assert_eq!(member_total(&json_of(&drum)), 0);
    })
}

#[test]
fn member_rows_ac_4_two_types_with_matching_edges_stay_ambiguous() {
    crate::test_process::run_test(None, || {
        let fx = size_fixture("size-pair", SIZE_USES_PAIR);

        let out = fx.run(&["refs", "Size", "--json"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let json = json_of(&out);
        assert_eq!(json["outcome"], "ambiguous", "{json}");
        let mut owners: Vec<&str> = json["candidates"]
            .as_array()
            .expect("candidates")
            .iter()
            .map(|c| c["owner"].as_str().expect("owner"))
            .collect();
        owners.sort_unstable();
        assert_eq!(owners, ["Shapes.Box", "Shapes.Crate"], "{json}");

        let text = fx.run(&["refs", "Size"]);
        assert_eq!(text.status.code(), Some(1), "{text:?}");
        assert!(!stdout_of(&text).contains("Drum"), "{}", stdout_of(&text));
    })
}

#[test]
fn member_rows_ac_4_pick_uses_the_same_rule() {
    crate::test_process::run_test(None, || {
        let fx = size_fixture("size-pick", SIZE_USES_PAIR);

        for nth in ["1", "2"] {
            let out = fx.run(&["refs", "Size", "--pick", nth, "--json"]);
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            let json = json_of(&out);
            let id = json["members"][0]["id"].as_str().expect("id");
            let row = match id {
                "Shapes.Box.Size" => 9,
                "Shapes.Crate.Size" => 10,
                other => panic!("a pick answers one declared type, not {other}: {json}"),
            };
            assert_eq!(
                member_rows(&json),
                vec![(row, None)],
                "the picked type's answer keeps only its own recorded Size read"
            );
        }
    })
}

const WIDGET_TWICE: &str = "\
using Shapes;

namespace Shapes
{
    public class Consumer
    {
        public int Twice(Widget w)
        {
            return w.Width + w.Width;
        }
    }
}
";

#[test]
fn member_rows_ac_5_two_reads_of_one_member_keep_two_rows() {
    crate::test_process::run_test(None, || {
        let fx = widget_fixture("two-reads", WIDGET_TWICE);

        let out = fx.run(&["refs", "Widget.Width", "--json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(
            member_rows(&json_of(&out)),
            vec![(9, Some(0)), (9, Some(1))],
            "two real reads of one member are two rows"
        );
    })
}

const WIDGET_ALONE: &str = "\
using Shapes;

namespace Shapes
{
    public class Consumer
    {
        public int Alone(Widget w)
        {
            return w.Width;
        }
    }
}
";

#[test]
fn member_rows_ac_5_a_member_alone_on_its_line_keeps_its_row() {
    crate::test_process::run_test(None, || {
        let fx = widget_fixture("alone", WIDGET_ALONE);

        let out = fx.run(&["refs", "Widget.Width", "--json"]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(member_rows(&json_of(&out)), vec![(9, None)]);
    })
}
