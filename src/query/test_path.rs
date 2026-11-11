// What makes a file a TEST file for `tests` and `impact`: the one definition
// every consumer reads, so the two verbs and the `tests` bus filter always
// agree. Three vouches, checked most specific first: an attributed test def
// declared in the file, the project model placing the file in a test project,
// and -- for a TypeScript or JavaScript file neither of those reaches -- the
// file's own name.

use super::coverage::TestVia;
use super::index::GraphIndex;

// Explicitly classify .ts, .tsx, .mts, .cts, .js, .jsx, .mjs and .cjs:
// a newly readable suffix needs its own test-path decision.
const TEST_EXTENSIONS: [&str; 8] = [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];
const TEST_SUFFIXES: [&str; 16] = [
    ".spec.ts",
    ".spec.tsx",
    ".spec.mts",
    ".spec.cts",
    ".spec.js",
    ".spec.jsx",
    ".spec.mjs",
    ".spec.cjs",
    ".test.ts",
    ".test.tsx",
    ".test.mts",
    ".test.cts",
    ".test.js",
    ".test.jsx",
    ".test.mjs",
    ".test.cjs",
];
const TESTS_SEGMENT: &str = "__tests__";

/// Whether `file` is named as a test file: one of the `*.spec`/`*.test`
/// suffixes this module lists, or a file of a classified extension below a
/// directory segment exactly `__tests__`.
pub(crate) fn is_test_path(file: &str) -> bool {
    let Ok(path) = crate::repo_path::RepoPath::from_key(file) else {
        return false;
    };
    if !TEST_EXTENSIONS
        .iter()
        .any(|ext| path.bytes().ends_with(ext.as_bytes()))
    {
        return false;
    }
    if TEST_SUFFIXES
        .iter()
        .any(|suffix| path.bytes().ends_with(suffix.as_bytes()))
    {
        return true;
    }
    let mut parts: Vec<_> = path.components().collect();
    parts.pop();
    parts.contains(&TESTS_SEGMENT.as_bytes())
}

/// Which vouch, if any, makes `file` a test file.
pub(crate) fn test_via(index: &GraphIndex, file: &str) -> Option<TestVia> {
    if index.test_defs_by_file.contains_key(file) {
        return Some(TestVia::Attribute);
    }
    if let Some(project) = &index.project {
        if project
            .unit_of_file(file)
            .is_some_and(|u| project.units[u].test)
        {
            return Some(TestVia::Project);
        }
    }
    is_test_path(file).then_some(TestVia::Path)
}
