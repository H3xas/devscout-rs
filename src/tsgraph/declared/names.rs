//! Name and extension text that the declared resolver and its neighbours
//! share.
//!
//! Each function reads its argument alone, so one reading of a package name,
//! a declaration suffix and the extension replacement rows serves every
//! lookup.

use crate::tsgraph::extension_of;
use crate::tsgraph::packages::Package;

// TypeScript's `pathIsRelative` matches `.` and `..`, and a leading `.\` or
// `..\`. An `imports` target in that form goes to a module lookup from the
// package directory. A target that starts with `../`, `/` or a drive root does
// not, so the walk leaves it alone.
pub(super) fn is_relative_import_target(target: &str) -> bool {
    target == "." || target == ".." || target.starts_with(".\\") || target.starts_with("..\\")
}

pub(super) fn is_typescript_extension(extension: &str) -> bool {
    matches!(extension, ".ts" | ".tsx" | ".mts" | ".cts")
}

pub(super) fn is_javascript_extension(extension: &str) -> bool {
    matches!(extension, ".js" | ".jsx" | ".mjs" | ".cjs")
}

// TypeScript reads a relative name whose last segment is `.` or `..` as a
// directory, so a same-named sibling file never answers it.
pub(super) fn names_directory(spec: &str) -> bool {
    let relative = matches!(spec, "." | "..") || spec.starts_with("./") || spec.starts_with("../");
    relative
        && matches!(
            spec.rsplit('/').find(|segment| !segment.is_empty()),
            Some("." | "..")
        )
}

pub(in crate::tsgraph) fn entry_main(package: &Package) -> Option<&str> {
    package.main.as_deref().filter(|main| !main.is_empty())
}

pub(in crate::tsgraph) fn is_module(package: &Package) -> bool {
    package.module_type.as_deref() == Some("module")
}

// TypeScript takes a package-map target as the exact name the manifest writes.
// A target with no suffix, or with one it does not recognize, can only match
// that indexed entry; it never gains a source or output extension.
pub(super) fn supported_target_extension(path: &str) -> bool {
    let extension_owned = extension_of(path);
    let extension = extension_owned.as_str();
    is_typescript_extension(extension) || is_javascript_extension(extension)
}

pub(in crate::tsgraph) fn is_declaration(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|suffix| crate::repo_path::has_suffix(path, suffix))
}

pub(in crate::tsgraph) fn package_name(spec: &str) -> (String, String) {
    let count = if spec.starts_with('@') { 2 } else { 1 };
    let mut parts = spec.split('/');
    let name = parts.by_ref().take(count).collect::<Vec<_>>().join("/");
    let rest = parts.collect::<Vec<_>>().join("/");
    let subpath = if rest.is_empty() {
        ".".to_string()
    } else {
        format!("./{rest}")
    };
    (name, subpath)
}
