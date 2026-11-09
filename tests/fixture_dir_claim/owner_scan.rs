use super::*;

fn calls_owner(node: tree_sitter::Node<'_>, source: &str, names: &BTreeSet<String>) -> bool {
    if node.kind() == "call_expression" {
        if let Some(function) = node.child_by_field_name("function") {
            let name = source[function.byte_range()].rsplit("::").next().unwrap();
            if names.contains(name) {
                return true;
            }
        }
    }
    let mut cursor = node.walk();
    let found = node
        .named_children(&mut cursor)
        .any(|child| calls_owner(child, source, names));
    found
}

fn lost_owners(source: &str) -> Vec<usize> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    let mut names = BTreeSet::from([
        "fresh_dir".to_string(),
        "claim_dir".to_string(),
        "no_git_root".to_string(),
    ]);
    let mut imports = vec![tree.root_node()];
    while let Some(node) = imports.pop() {
        if node.kind() == "use_as_clause" {
            if let (Some(path), Some(alias)) = (
                node.child_by_field_name("path"),
                node.child_by_field_name("alias"),
            ) {
                if names.contains(source[path.byte_range()].rsplit("::").next().unwrap()) {
                    names.insert(source[alias.byte_range()].to_string());
                }
            }
        }
        let mut cursor = node.walk();
        imports.extend(node.named_children(&mut cursor));
    }
    let mut pending = vec![tree.root_node()];
    let mut problems = Vec::new();
    while let Some(node) = pending.pop() {
        if node.kind() == "static_item" {
            if let Some(kind) = node.child_by_field_name("type") {
                let kind = &source[kind.byte_range()];
                if (kind.contains("OnceLock") || kind.contains("LazyLock"))
                    && ["Fixture", "TestPath", "OwnedValue"]
                        .iter()
                        .any(|name| kind.contains(name))
                {
                    problems.push(node.start_position().row + 1);
                }
            }
        }
        if node.kind() == "function_item" {
            if let (Some(kind), Some(body)) = (
                node.child_by_field_name("return_type"),
                node.child_by_field_name("body"),
            ) {
                let kind = &source[kind.byte_range()];
                let raw = kind.contains("PathBuf") || kind == "Graph" || kind.ends_with("::Graph");
                let owned = kind.contains("TestPath") || kind.contains("OwnedValue");
                if raw && !owned && calls_owner(body, source, &names) {
                    problems.push(node.start_position().row + 1);
                }
            }
        }
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    problems
}

#[test]
fn test_temp_cleanup_ac_1_owner_discarding_returns_are_refused() {
    crate::test_process::run_test(None, || {
        for source in [
            "static F: OnceLock<Fixture> = OnceLock::new();",
            "static F: LazyLock<TestPath> = LazyLock::new(|| fresh_dir(\"x\"));",
            "fn f() -> PathBuf { fresh_dir(\"x\").as_path().to_path_buf() }",
            "fn f() -> PathBuf { std::fs::canonicalize(fresh_dir(\"x\")).unwrap() }",
            "use test_process::fresh_dir as allocate; fn f() -> PathBuf { allocate(\"x\").as_path().to_path_buf() }",
            "fn f() -> Graph { let root = fresh_dir(\"x\"); graph(&root) }",
            "fn f() -> Graph { resolve_graph(&no_git_root(), &[]) }",
        ] { assert_eq!(lost_owners(source).len(), 1, "{source}"); }
        for source in [
            "static WORDS: OnceLock<HashSet<&str>> = OnceLock::new();",
            "fn f() -> TestPath { fresh_dir(\"x\").canonicalize().unwrap() }",
            "fn f() -> OwnedValue<Graph> { let root = fresh_dir(\"x\"); OwnedValue::new(graph(&root), root) }",
            "fn f() -> PathBuf { PathBuf::from(\"an observation\") }",
        ] { assert!(lost_owners(source).is_empty(), "{source}"); }
    });
}

#[test]
fn test_temp_cleanup_ac_1_the_tree_preserves_allocator_owners() {
    crate::test_process::run_test(None, || {
        let mut problems = Vec::new();
        for (file, bytes) in tree_sources() {
            for line in lost_owners(std::str::from_utf8(&bytes).unwrap()) {
                problems.push(format!(
                    "{file}:{line}: allocation returns without its owner"
                ));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    });
}

fn tool_bypass(name: &str, source: &str) -> bool {
    let source = source.replace(
        "tempfile.mkdtemp(dir=self._dir.name)",
        "nested-owned-directory",
    );
    match name.rsplit('.').next().unwrap() {
        "py" => {
            source.contains("tempfile.TemporaryDirectory(") || source.contains("tempfile.mkdtemp(")
        }
        "sh" => source.contains("mktemp -d"),
        "mjs" => source.contains("mkdtempSync("),
        "cs" => source.contains("Path.GetTempPath()"),
        _ => false,
    }
}

#[test]
fn test_temp_cleanup_ac_1_tool_selftests_use_their_owner_adapter() {
    crate::test_process::run_test(None, || {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools");
        let mut pending = vec![root.clone()];
        let mut problems = Vec::new();
        while let Some(path) = pending.pop() {
            for entry in fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    if !matches!(
                        entry.file_name().to_str(),
                        Some("bin" | "obj" | "node_modules" | "__pycache__")
                    ) {
                        pending.push(path);
                    }
                    continue;
                }
                let name = path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let candidate = name.contains("selftest")
                    || name.starts_with("test_")
                    || name.starts_with("scout-semantic.Tests/");
                if !candidate
                    || matches!(
                        name.as_str(),
                        "test_temp.py" | "scout-semantic.Tests/TestTemp.cs"
                    )
                {
                    continue;
                }
                if tool_bypass(&name, &fs::read_to_string(&path).unwrap()) {
                    problems.push(name);
                }
            }
        }
        assert!(
            problems.is_empty(),
            "unowned tool allocations: {problems:?}"
        );
        for (name, source) in [
            ("selftest.sh", "mktemp -d"),
            ("test_x.py", "tempfile.TemporaryDirectory()"),
            ("selftest.mjs", "mkdtempSync('x')"),
            ("Case.cs", "Path.GetTempPath()"),
        ] {
            assert!(tool_bypass(name, source));
        }
    });
}
