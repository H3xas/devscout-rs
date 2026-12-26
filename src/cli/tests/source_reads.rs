//! How many source files one answer reads: none for a mark in a fresh checkout,
//! and otherwise each file that the answer shows once.

use std::path::Path;

use crate::cli::call::query_call;
use crate::cli::session;
use crate::query::SOURCE_READS;

const SERVICE_CS: &str = "namespace App;\npublic class Service\n{\n    public void Run() { }\n}\n";
const CALLER_CS: &str =
    "namespace App;\npublic class Caller\n{\n    void Go(Service s) { s.Run(); }\n}\n";
// Two types with one name and one member name, all in one file.
const TWINS_CS: &str = "namespace P\n{\n    public class Order { public void Close() { } }\n}\nnamespace Q\n{\n    public class Order { public void Close() { } }\n}\n";
const SHOP_TS: &str = "export function price() { return 1; }\n";
const CART_TS: &str =
    "import { price } from './shop';\nexport function total() { return price(); }\n";
const HANDLER_CS: &str =
    "namespace App;\npublic record Started;\npublic class Handler : IConsumer<Started> { }\n";
const SENDER_CS: &str = "namespace App;\npublic class Sender\n{\n    void Go(IBus bus) { bus.Publish(new Started()); }\n}\n";
const FILES: [(&str, &str); 7] = [
    ("src/Service.cs", SERVICE_CS),
    ("src/Caller.cs", CALLER_CS),
    ("src/Twins.cs", TWINS_CS),
    ("src/shop.ts", SHOP_TS),
    ("src/cart.ts", CART_TS),
    ("src/Handler.cs", HANDLER_CS),
    ("src/Sender.cs", SENDER_CS),
];

fn mapped(prefix: &str, with_git: bool) -> crate::test_process::TestPath {
    let root = crate::test_process::fresh_dir(&format!("scout-cli-{prefix}"));
    std::fs::create_dir_all(root.join("src")).unwrap();
    for (file, text) in FILES {
        std::fs::write(root.join(file), text).unwrap();
    }
    if with_git {
        for args in [
            &["init", "-q", "."][..],
            &["add", "-A"],
            &["commit", "-qm", "init"],
        ] {
            let out = crate::test_process::git_command()
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
        }
    } else {
        std::fs::create_dir_all(root.join(".scout")).unwrap();
    }
    let options = crate::mapcmd::MapOptions::default();
    crate::mapcmd::map_repo(&root, &[], options).unwrap();
    root
}

fn reads(root: &Path, args: &[&str]) -> usize {
    SOURCE_READS.with(|reads| reads.set(0));
    let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let call = query_call(root, &args);
    assert_ne!(
        call.code,
        crate::exit::EXIT_USAGE,
        "{args:?}: {}{}",
        call.stdout,
        call.stderr
    );
    SOURCE_READS.with(std::cell::Cell::get)
}

#[test]
fn rows_after_edit_ac_5_a_fresh_checkout_reads_nothing_for_a_mark() {
    crate::test_process::run_test(None, || {
        let root = mapped("reads-fresh", true);
        for verb in ["refs", "read", "impact", "tests"] {
            assert_eq!(reads(&root, &[verb, "Order"]), 0, "{verb}");
            assert_eq!(reads(&root, &[verb, "Order.Close"]), 0, "{verb}");
        }
        assert_eq!(
            reads(&root, &["refs", "Service.Run"]),
            1,
            "the caller file, whose line the row shows"
        );
        assert_eq!(reads(&root, &["refs", "Order.Close", "--pick", "all"]), 0);
    })
}

#[test]
fn rows_after_edit_ac_5_a_folder_without_git_reads_each_file_once() {
    crate::test_process::run_test(None, || {
        let root = mapped("reads-plain", false);
        assert_eq!(
            reads(&root, &["refs", "Service.Run"]),
            2,
            "the declaring file and the caller file"
        );
        for verb in ["refs", "read", "impact", "tests"] {
            for seed in ["Order", "Order.Close"] {
                assert_eq!(reads(&root, &[verb, seed]), 1, "{verb} {seed}");
                assert_eq!(
                    reads(&root, &[verb, seed, "--pick", "all"]),
                    1,
                    "every candidate of {verb} {seed} is in one file"
                );
            }
        }
    })
}

// A later line of a batch compares what the asked format prints: every file
// that is in the text, and no other.
#[test]
fn rows_after_edit_ac_5_a_later_batch_line_reads_the_files_it_shows() {
    crate::test_process::run_test(None, || {
        let root = mapped("reads-batch", false);
        let mut targets = 0;
        for seed in [
            &["refs", "Caller", "--out"][..],
            &["refs", "Service.Run"],
            &["refs", "Handler"],
            &["refs", "Sender", "--out"],
            &["refs", "price"],
            &["refs", "total", "--out"],
            &["read", "Handler"],
            &["read", "price"],
            &["impact", "Handler"],
            &["impact", "price"],
            &["tests", "Handler"],
            &["tests", "price"],
        ] {
            let mut shown = Vec::new();
            for format in [&[][..], &["--compact"], &["--json"]] {
                let args = [seed, format].concat();
                let _batch = session::enter_batch();
                reads(&root, &["refs", "Order"]);
                let read = reads(&root, &args);
                let owned: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
                let text = query_call(&root, &owned).stdout;
                let named = FILES.iter().filter(|(file, _)| text.contains(file));
                let named: Vec<&str> = named.map(|(file, _)| *file).collect();
                assert_eq!(read, named.len(), "{args:?} names {named:?}: {text}");
                shown.push(read);
            }
            targets += usize::from(shown[1] < shown[0]);
        }
        assert!(targets >= 3, "some compact answers leave a target out");
    })
}

// The `next:` line leaves out a command whose path holds a line break, so the
// answer does not show that file. `--json` holds the command.
#[cfg(unix)]
#[test]
fn rows_after_edit_ac_5_a_later_batch_line_skips_a_command_that_is_left_out() {
    crate::test_process::run_test(None, || {
        let root = mapped("reads-left-out", false);
        std::fs::write(root.join("src/Lone\nextra.cs"), "public class Lone { }\n").unwrap();
        let options = crate::mapcmd::MapOptions::default();
        crate::mapcmd::map_repo(&root, &[], options).unwrap();
        for (args, files) in [
            (&["tests", "Lone"][..], 0),
            (&["tests", "Lone", "--compact"], 0),
            (&["tests", "Lone", "--json"], 1),
            (&["tests", "Service"], 1),
        ] {
            let _batch = session::enter_batch();
            reads(&root, &["refs", "Order"]);
            assert_eq!(reads(&root, args), files, "{args:?}");
        }
    })
}
