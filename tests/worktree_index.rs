//! Independent indexes across real Git worktrees.

#[path = "freshness_fixture/mod.rs"]
mod fixture;
#[path = "worktree_index_fixture/mod.rs"]
mod support;
mod test_process;

use fixture::{Fixture, BASELINE};
use std::fs;
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

#[cfg(unix)]
#[test]
fn worktree_index_ac_1_symlinked_git_directory_keeps_one_store() {
    test_process::run_test(None, || {
        let f = Fixture::empty("worktree-admin-link");
        for (path, body) in BASELINE {
            f.write(path, body);
        }
        let head = f.commit_all("init");
        let admin = f.base.join(".repo/projects/app.git");
        fs::create_dir_all(admin.parent().unwrap()).unwrap();
        let dot_git = f.root.join(".git");
        fs::rename(&dot_git, &admin).unwrap();
        std::os::unix::fs::symlink("../.repo/projects/app.git", &dot_git).unwrap();
        share_git_directories(&admin, "../../project-objects/app.git");
        assert_eq!(f.head(), head);

        support::map(&f, &f.root, ".");
        assert_eq!(
            support::store(&f.root),
            admin.canonicalize().unwrap().join("scout/index")
        );
        assert!(admin.join("scout/index/manifest.json").is_file());
        support::answers(&f, &f.root);

        fs::write(admin.join("common-path"), ".\n").unwrap();
        std::os::unix::fs::symlink("common-path", admin.join("commondir")).unwrap();
        let out = f.run(&["map", "."]);
        assert!(!out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("unreadable worktree metadata"));
        fs::remove_file(admin.join("commondir")).unwrap();

        fs::remove_file(&dot_git).unwrap();
        std::os::unix::fs::symlink("../.repo/projects/missing.git", &dot_git).unwrap();
        let out = f.run(&["map", "."]);
        assert!(!out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("unreadable worktree metadata"));
    });
}

#[cfg(unix)]
#[test]
fn worktree_index_ac_1_submodule_with_shared_objects_keeps_its_own_store() {
    test_process::run_test(None, || {
        use std::os::unix::fs::symlink;
        let f = Fixture::empty("worktree-shared-objects");
        f.write("src/Parent.cs", "public class ParentOnly {}\n");
        f.commit_all("init");
        let sub = f.root.join("sub");
        for (path, body) in BASELINE {
            f.write(&format!("sub/{path}"), body);
        }
        fixture::git(&sub, &["init", "-q", "-b", "main", "."]);
        fixture::git(&sub, &["add", "-A"]);
        let tree = fixture::git(&sub, &["write-tree"]);
        let head = fixture::git(&sub, &["commit-tree", &tree, "-m", "init"]);
        fixture::git(&sub, &["update-ref", "refs/heads/main", &head]);

        let parent = f.base.join(".repo/projects/app.git");
        fs::create_dir_all(parent.parent().unwrap()).unwrap();
        fs::rename(f.root.join(".git"), &parent).unwrap();
        symlink("../.repo/projects/app.git", f.root.join(".git")).unwrap();
        share_git_directories(&parent, "../../project-objects/app.git");
        let admin = parent.join("modules/sub");
        fs::create_dir(parent.join("modules")).unwrap();
        fs::rename(sub.join(".git"), &admin).unwrap();
        fs::write(
            sub.join(".git"),
            "gitdir: ../../.repo/projects/app.git/modules/sub\n",
        )
        .unwrap();
        share_git_directories(&admin, "../../subproject-objects/app_sub.git");
        assert_eq!(fixture::git(&sub, &["rev-parse", "HEAD"]), head);

        support::map(&f, &sub, ".");
        support::map(&f, &f.root, "src");
        let store = admin.canonicalize().unwrap().join("scout/index");
        assert_eq!(support::store(&sub), store);
        assert!(store.join("manifest.json").is_file());
        support::answers(&f, &sub);
        assert!(f.run(&["read", "ParentOnly"]).status.success());

        let refused = |case: &str| {
            let out = f.run_in(&sub, &["map", "."]);
            assert!(!out.status.success(), "{case}: {out:?}");
            assert!(
                String::from_utf8_lossy(&out.stdout).contains("unreadable worktree metadata"),
                "{case}: {out:?}"
            );
            assert!(!sub.join(".scout").exists(), "{case}");
        };
        let held = f.base.join("held");
        for name in ["scout", "scout/index", "scout/index/graph"] {
            fs::rename(admin.join(name), &held).unwrap();
            symlink(&held, admin.join(name)).unwrap();
            refused(name);
            fs::remove_file(admin.join(name)).unwrap();
            fs::rename(&held, admin.join(name)).unwrap();
        }
        let objects = admin.join("objects");
        fs::remove_file(&objects).unwrap();
        refused("missing objects");
        for target in ["absent", "HEAD"] {
            symlink(target, &objects).unwrap();
            refused(target);
            fs::remove_file(&objects).unwrap();
        }
        fs::write(&objects, b"").unwrap();
        refused("objects file");
    });
}

/// Moves the directories that checkouts can share to `shared`, a path relative
/// to `admin`, and links them back.
#[cfg(unix)]
fn share_git_directories(admin: &Path, shared: &str) {
    let store = admin.join(shared);
    fs::create_dir_all(&store).unwrap();
    for name in ["hooks", "objects", "rr-cache"] {
        let local = admin.join(name);
        if local.exists() {
            fs::rename(&local, store.join(name)).unwrap();
        } else {
            fs::create_dir(store.join(name)).unwrap();
        }
        std::os::unix::fs::symlink(format!("{shared}/{name}"), &local).unwrap();
    }
}

#[test]
fn worktree_index_ac_7_a_lock_replaced_during_the_wait_is_refused() {
    test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("worktree-replaced-lock", BASELINE);
        let store = support::store(&f.root);
        let manifest = fs::read(store.join("manifest.json")).unwrap();
        let out = import_while_claimed(&f, &f.root, &["map", "."], || {
            let replacement = store.join("replacement");
            fs::write(&replacement, b"").unwrap();
            fs::rename(&replacement, store.join("map.lock")).unwrap();
        });
        assert!(!out.status.success(), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("unreadable worktree metadata"),
            "{out:?}"
        );
        assert_eq!(fs::read(store.join("manifest.json")).unwrap(), manifest);
    });
}

#[test]
fn worktree_index_ac_2_answers_and_artifacts_survive_alternating_maps() {
    test_process::run_test(None, || {
        let test_source = "using App.Widgets;\nnamespace App.Tests { public class WidgetTests { [Fact] public void RenderWorks(IWidget widget) { widget.Render(); } } }\n";
        let mut files = BASELINE.to_vec();
        files.push(("tests/WidgetTests.cs", test_source));
        let (f, _) = Fixture::mapped("worktree-answers", &files);
        let a = f.add_worktree("sibling-a");
        let b = f.add_worktree("sibling-b");
        let nested = f.add_nested_worktree("worktrees/nested");
        let original = support::answers(&f, &f.root);
        assert!(
            String::from_utf8_lossy(&original[4]).contains("tests/WidgetTests.cs"),
            "{}",
            String::from_utf8_lossy(&original[4])
        );
        let original_bytes = support::inventory(&support::store(&f.root));
        for (i, root) in [&a.as_path(), &b.as_path(), &nested.as_path()]
            .iter()
            .enumerate()
        {
            let text = format!("{}{}", "\n".repeat((i + 1) * 7), BASELINE[0].1);
            fs::write(root.join("src/IWidget.cs"), text).unwrap();
            fs::write(
                root.join("tests/WidgetTests.cs"),
                format!(
                    "{}{}",
                    "\n".repeat(i + 2),
                    test_source.replace("RenderWorks", &format!("RenderWorks{i}"))
                ),
            )
            .unwrap();
            support::map(&f, root, ".");
            assert_eq!(support::answers(&f, &f.root), original);
            assert_eq!(support::inventory(&support::store(&f.root)), original_bytes);
        }
        let snapshots: Vec<_> = [&a.as_path(), &b.as_path(), &nested.as_path()]
            .iter()
            .map(|root| {
                (
                    support::answers(&f, root),
                    support::inventory(&support::store(root)),
                )
            })
            .collect();
        fs::write(a.join("src/IWidget.cs"), format!("\n\n{}", BASELINE[0].1)).unwrap();
        support::map(&f, &a, "src");
        for (i, root) in [&b.as_path(), &nested.as_path()].iter().enumerate() {
            assert_eq!(support::answers(&f, root), snapshots[i + 1].0);
            assert_eq!(
                support::inventory(&support::store(root)),
                snapshots[i + 1].1
            );
        }
        assert_ne!(support::answers(&f, &a), snapshots[0].0);
        assert_eq!(support::answers(&f, &f.root), original);
    });
}

#[test]
fn worktree_index_ac_3_reuse_and_scopes_are_worktree_local() {
    test_process::run_test(None, || {
        let mut files = BASELINE.to_vec();
        files.push(("outside/Only.cs", "public class OutsideScope {}\n"));
        let (f, _) = Fixture::mapped("worktree-reuse", &files);
        let linked = f.add_worktree("linked");
        let options = devscout_rs::mapcmd::MapOptions::default();
        let warm = devscout_rs::mapcmd::map_repo(&f.root, &[".".into()], options).unwrap();
        assert!(!warm.graph_rebuilt);
        let cold = devscout_rs::mapcmd::map_repo(&linked, &["src".into()], options).unwrap();
        assert!(cold.graph_rebuilt && cold.parsed_ast > 0);
        assert_eq!(cold.merged_out_of_scope, 0);
        let local = devscout_rs::manifest::read_manifest(&linked)
            .unwrap()
            .unwrap();
        assert!(local
            .get("entries")
            .unwrap()
            .get("outside/Only.cs")
            .is_none());
        let warm = devscout_rs::mapcmd::map_repo(
            &f.root,
            &[".".into()],
            devscout_rs::mapcmd::MapOptions::default(),
        )
        .unwrap();
        assert!(!warm.graph_rebuilt);
        assert_ne!(support::store(&f.root), support::store(&linked));
    });
}

#[test]
fn worktree_index_ac_4_entry_paths_exports_and_attachments_select_local_artifacts() {
    test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("worktree-entry", BASELINE);
        let linked = f.add_worktree("linked");
        fs::write(linked.join("src/Local.cs"), "public class LinkedOnly {}\n").unwrap();
        support::map(&f, &linked, ".");
        let expected = f.run_in(&linked, &["read", "LinkedOnly", "--json"]);
        assert!(expected.status.success(), "{expected:?}");
        let from_subdir = f.run_in(&linked.join("src"), &["read", "LinkedOnly", "--json"]);
        assert_eq!(from_subdir.stdout, expected.stdout);
        let from_c = f.run(&[
            "-C",
            linked.to_str().unwrap(),
            "read",
            "LinkedOnly",
            "--json",
        ]);
        assert_eq!(from_c.stdout, expected.stdout);
        let local_export = f.run_in(&linked, &["export"]);
        let main_export = f.run(&["export"]);
        assert!(local_export.status.success() && main_export.status.success());
        assert!(String::from_utf8_lossy(&local_export.stdout).contains("LinkedOnly"));
        assert!(!String::from_utf8_lossy(&main_export.stdout).contains("LinkedOnly"));
        let input = f.base.join("edges.json");
        fs::write(&input, br#"{"schemaVersion":1,"format":"flowtrace-edges","tool":"fixture","provenance":{"id":"local","producer":"fixture","formatVersion":1},"edges":[]}"#).unwrap();
        let imported = import_while_claimed(
            &f,
            &linked,
            &["import-edges", input.to_str().unwrap(), "--repo", "local"],
            || assert!(devscout_rs::graph::read_imported_edges(&linked).is_none()),
        );
        assert!(imported.status.success(), "{imported:?}");
        assert!(devscout_rs::graph::read_imported_edges(&linked).is_some());
        assert!(devscout_rs::graph::read_imported_edges(&f.root).is_none());
    });
}

#[test]
fn worktree_index_ac_8_legacy_indexes_are_preserved_and_never_adopted() {
    test_process::run_test(None, || {
        let (f, _) = Fixture::mapped("worktree-upgrade", BASELINE);
        let linked = f.add_worktree("linked");
        let legacy = f.root.join(".git/scout/manifest.json");
        fs::write(&legacy, b"{legacy foreign index}").unwrap();
        fs::create_dir_all(linked.join(".scout")).unwrap();
        fs::write(linked.join(".scout/manifest.json"), b"{legacy root index}").unwrap();
        let before = fs::read(&legacy).unwrap();
        let root_before = fs::read(linked.join(".scout/manifest.json")).unwrap();
        let out = f.run_in(&linked, &["export"]);
        assert!(!out.status.success());
        assert!(fixture::stderr_of(&out).contains("no-index"));
        assert!(devscout_rs::manifest::read_manifest(&linked)
            .unwrap()
            .is_none());
        let map = f.run_in(&linked, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let stderr = fixture::stderr_of(&map);
        let notices: Vec<_> = stderr
            .lines()
            .filter(|line| line.contains("retired Git manifests"))
            .collect();
        assert!(
            matches!(notices.as_slice(), [notice]
            if notice.contains(".scout/manifest.json")
                && notice.contains(".git/scout/manifest.json")
                && notice.contains("Delete these files")
                && !notice.contains("{legacy")),
            "{stderr}"
        );
        assert!(f.run_in(&linked, &["export"]).status.success());
        assert_eq!(fs::read(&legacy).unwrap(), before);
        assert_eq!(
            fs::read(linked.join(".scout/manifest.json")).unwrap(),
            root_before
        );

        fs::remove_file(&legacy).unwrap();
        let map = f.run_in(&linked, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let stderr = fixture::stderr_of(&map);
        assert!(stderr.contains("retired Git manifests"), "{stderr}");
        assert!(!stderr.contains(".git/scout/manifest.json"), "{stderr}");

        fs::remove_file(linked.join(".scout/manifest.json")).unwrap();
        let map = f.run_in(&linked, &["map", "."]);
        assert!(map.status.success(), "{map:?}");
        let stderr = fixture::stderr_of(&map);
        assert!(!stderr.contains("retired Git manifests"), "{stderr}");
    });
}

#[test]
fn worktree_index_ac_4_admitted_compiler_facts_and_status_are_local() {
    test_process::run_test(None, || {
        let (f, head) = Fixture::mapped("worktree-compiler-facts", BASELINE);
        let linked = f.add_worktree("linked");
        support::map(&f, &linked, ".");
        let mut candidate: serde_json::Value = serde_json::from_slice(
            &fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("fixtures/compiler-facts/candidate.json"),
            )
            .unwrap(),
        )
        .unwrap();
        candidate["sourceSnapshot"]["headSha"] = head.clone().into();
        let input = f.base.join("candidate.json");
        fs::write(&input, serde_json::to_vec(&candidate).unwrap()).unwrap();
        let imported = f.run_in(
            &linked,
            &["compiler-facts", "import", input.to_str().unwrap()],
        );
        assert!(imported.status.success(), "{imported:?}");
        assert!(devscout_rs::graph::read_compiler_facts(&linked).is_some());
        assert!(devscout_rs::graph::read_compiler_facts(&f.root).is_none());
        let sibling = f.run_in(&linked, &["compiler-facts", "status"]);
        let main = f.run(&["compiler-facts", "status"]);
        assert!(
            String::from_utf8_lossy(&sibling.stdout).contains("coverage: complete"),
            "{sibling:?}"
        );
        assert!(
            String::from_utf8_lossy(&main.stdout).contains("coverage: syntax-only"),
            "{main:?}"
        );

        let artifact = devscout_rs::graph::compiler_facts_json_path(&linked).unwrap();
        let before = fs::read(&artifact).unwrap();
        let tree = fixture::git(&linked, &["rev-parse", "HEAD^{tree}"]);
        let next = fixture::git(&linked, &["commit-tree", &tree, "-p", &head, "-m", "next"]);
        let refused = import_while_claimed(
            &f,
            &linked,
            &["compiler-facts", "import", input.to_str().unwrap()],
            || {
                fixture::git(&linked, &["update-ref", "HEAD", &next, &head]);
            },
        );
        assert!(!refused.status.success(), "{refused:?}");
        assert!(
            String::from_utf8_lossy(&refused.stdout).contains("source-snapshot-mismatch"),
            "{refused:?}"
        );
        assert_eq!(fs::read(&artifact).unwrap(), before);
    });
}

fn import_while_claimed(
    f: &Fixture,
    root: &Path,
    args: &[&str],
    while_blocked: impl FnOnce(),
) -> Output {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(support::store(root).join("map.lock"))
        .unwrap();
    lock.lock().unwrap();
    let log = f.base.join("claim-stderr");
    let mut child = f
        .devscout_in(root)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let stderr = fs::read_to_string(&log).unwrap();
        if stderr.contains("waiting for another map of this worktree") {
            break;
        }
        assert!(child.try_wait().unwrap().is_none(), "{args:?}: {stderr}");
        assert!(Instant::now() < deadline, "claim wait timed out: {stderr}");
        std::thread::sleep(Duration::from_millis(10));
    }
    while_blocked();
    drop(lock);

    let deadline = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "import timed out: {args:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}
