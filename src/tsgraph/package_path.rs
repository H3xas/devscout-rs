//! The `node_modules` join TypeScript makes for a package subpath.
//!
//! TypeScript reads a bare specifier as a package name and, after a `/`, a
//! subpath. A member with no `exports` map, and any member in node10, has its
//! subpath looked up inside the member directory. A subpath that holds `.`,
//! `..`, an empty segment or a backslash changes that directory before the
//! lookup, because TypeScript writes the whole specifier as one path under
//! `node_modules` and reads the package that the path then names.
//!
//! So `@probe/lib/../q/secret` reaches the member `@probe/q`, and
//! `@probe/lib/../../secret` reaches no member. This module computes that
//! landing; the resolver then applies the member's own no-map lookup to the
//! path that remains. A subpath with no `..` segment and no backslash keeps
//! the written lookup unchanged.

use super::declared::{package_name, Passes, Resolution, Resolver, Rows, Usage};
use super::disclosure::Reason;
use super::modes::Mode;
use super::packages::Package;
use super::workspaces::Workspace;
use super::{join_rel, join_written};
use crate::tsgraph::declared::entry_main;

/// Where a package subpath lands after its text is read as a path under
/// `node_modules`.
pub(super) enum Landing {
    /// The subpath holds no `..` segment and no backslash, so its written
    /// text decides the lookup.
    Written,
    /// The path names a package, with the path that remains after the name.
    Named {
        name: String,
        rest: String,
        dir_mark: bool,
    },
    /// The path climbs above the `node_modules` directory.
    Above,
}

/// Reads `raw_name` and `rest` as one path under `node_modules`. Both `/` and
/// `\` separate segments, a `.` or empty segment drops, and a `..` segment
/// removes the segment before it. A trailing separator stays as a directory
/// mark; a final `.` or `..` segment adds none.
pub(super) fn landing(raw_name: &str, rest: &str) -> Landing {
    if !rest.contains('\\') && !rest.split('/').any(|segment| segment == "..") {
        return Landing::Written;
    }
    let mut segments: Vec<&str> = Vec::new();
    let mut dir_mark = false;
    let joined = format!("{raw_name}/{rest}");
    for segment in joined.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            dir_mark = segment.is_empty();
            continue;
        }
        dir_mark = false;
        if segment == ".." {
            if segments.pop().is_none() {
                return Landing::Above;
            }
            continue;
        }
        segments.push(segment);
    }
    let count = if segments.first().is_some_and(|first| first.starts_with('@')) {
        2
    } else {
        1
    };
    Landing::Named {
        name: segments
            .iter()
            .take(count)
            .copied()
            .collect::<Vec<_>>()
            .join("/"),
        rest: segments
            .iter()
            .skip(count)
            .copied()
            .collect::<Vec<_>>()
            .join("/"),
        dir_mark,
    }
}

impl Resolver<'_> {
    /// The bare lookup of one workspace member. A member with an `exports` map
    /// outside node10 keeps the map lookup; every other member takes the
    /// landing of its subpath under `node_modules`.
    pub(super) fn member_target(
        &self,
        workspace: &Workspace,
        package: &Package,
        spec: &str,
        mode: Mode,
        usage: Usage,
        conditions: &[String],
    ) -> Resolution {
        let (raw_name, subpath) = package_name(spec);
        if mode != Mode::Node10 && package.exports.is_some() {
            return self.package_target(package, &subpath, mode, usage, conditions, Passes::Two);
        }
        let rest = subpath.strip_prefix("./").unwrap_or("");
        match landing(&raw_name, rest) {
            Landing::Written => {
                self.package_target(package, &subpath, mode, usage, conditions, Passes::Two)
            }
            Landing::Above => Resolution::Unresolved(Reason::SubpathAboveNodeModules),
            Landing::Named {
                name,
                rest,
                dir_mark,
            } => self.landed_target(workspace, &name, &rest, dir_mark, mode, usage),
        }
    }

    // A landing name is looked up in the same workspace as the raw name. Its
    // own `exports` map is not read, because TypeScript reaches the member
    // directory through `node_modules`, not through a map.
    fn landed_target(
        &self,
        workspace: &Workspace,
        name: &str,
        rest: &str,
        dir_mark: bool,
        mode: Mode,
        usage: Usage,
    ) -> Resolution {
        let Some(members) = workspace.members.get(name) else {
            return Resolution::Unresolved(Reason::BarePackageOutsideWorkspace);
        };
        if members.len() > 1 {
            return Resolution::Unresolved(Reason::AmbiguousWorkspaceName);
        }
        let Some(package) = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.by_dir.get(&members[0]))
        else {
            return Resolution::Unresolved(Reason::ConfigurationRefused);
        };
        if rest.is_empty() {
            return self.no_map_target(package, ".", mode, usage);
        }
        if !dir_mark {
            return self.no_map_target(package, &format!("./{rest}"), mode, usage);
        }
        if matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import) {
            return self.esm_subpath(package, &format!("./{rest}/"));
        }
        self.directory_target(package, rest)
    }

    // A landed path that ends in a separator names a directory, so a
    // same-named sibling file never answers it. The directory answers through
    // the `main` of its own manifest, then its `index`.
    fn directory_target(&self, package: &Package, rest: &str) -> Resolution {
        let Some(dir) = join_rel(&package.dir, rest) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        let main = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.by_dir.get(&dir))
            .and_then(entry_main)
            .and_then(|main| join_written(&dir, main));
        if let Some(target) = main {
            if let Resolution::Resolved(hit) =
                self.package_file(package, &target, false, false, Rows::Stem)
            {
                return Resolution::Resolved(hit);
            }
        }
        join_rel(&dir, "index").map_or(Resolution::Unresolved(Reason::TargetNotIndexed), |index| {
            self.package_file(package, &index, false, false, Rows::Stem)
        })
    }
}
