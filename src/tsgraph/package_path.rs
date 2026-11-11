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

use super::declared::{package_name, Origin, Passes, Resolution, Resolver, Rows, Usage};
use super::disclosure::Reason;
use super::modes::Mode;
use super::packages::Package;
use super::workspaces::Workspace;
use super::{join_rel, main_target};
use crate::tsgraph::declared::{is_declaration, is_module};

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
            // Workspace exports use combinePaths, while self-name lookup keeps its ./ prefix.
            let rest = subpath.strip_prefix("./").unwrap_or("").replace('\\', "/");
            let subpath = if rest.is_empty() {
                ".".to_string()
            } else if rest.starts_with('/') {
                rest
            } else {
                format!("./{rest}")
            };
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
            if matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import) {
                return self.esm_landed_root(package);
            }
            return self.landed_root(package);
        }
        if !dir_mark {
            return self.no_map_target(package, &format!("./{rest}"), mode, usage, Origin::Landed);
        }
        if matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import) {
            return self.esm_subpath(package, &format!("./{rest}/"), Origin::Landed);
        }
        self.directory_target(package, rest)
    }

    // A landed package root reads the `main` of that member only. Unlike a
    // written root, an ESM import has no member `index` fallback, so a `main`
    // that reaches nothing gives no target.
    pub(super) fn esm_landed_root(&self, package: &Package) -> Resolution {
        let Some((target, dir_mark)) = main_target(package, &package.dir) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        if is_declaration(&target) && self.files.contains(target.as_str()) {
            return Resolution::Unresolved(Reason::DeclarationOnlyTarget);
        }
        if is_module(package) {
            if dir_mark {
                return Resolution::Unresolved(Reason::DirectoryImportNotAllowed);
            }
            return self.written_entry(package, &target);
        }
        self.landed_main(package, &target, dir_mark)
    }

    // A landed package root reads its `main` as a file, then as the `index` of
    // the directory that `main` names. A `main` that reaches nothing falls back
    // to the member's own `index`, as TypeScript reads a CommonJS package root.
    // A declaration entry that exists stays terminal, because no index stands
    // in for it.
    pub(super) fn landed_root(&self, package: &Package) -> Resolution {
        if let Some((target, dir_mark)) = main_target(package, &package.dir) {
            match self.landed_main(package, &target, dir_mark) {
                Resolution::Resolved(hit) => return Resolution::Resolved(hit),
                Resolution::Unresolved(Reason::DeclarationOnlyTarget)
                    if self.files.contains(target.as_str()) =>
                {
                    return Resolution::Unresolved(Reason::DeclarationOnlyTarget)
                }
                _ => {}
            }
        }
        join_rel(&package.dir, "index")
            .map_or(Resolution::Unresolved(Reason::TargetNotIndexed), |index| {
                self.package_file(package, &index, false, false, Rows::Stem)
            })
    }

    // A landed `main` answers as a file, then as the `index` of the directory
    // it names. A main whose text ends in a separator names a directory, so a
    // same-named sibling file never answers it. TypeScript does not read a
    // manifest inside that directory again, so a nested `main` never answers
    // the member's own entry.
    fn landed_main(&self, package: &Package, target: &str, dir_mark: bool) -> Resolution {
        if dir_mark {
            return join_rel(target, "index")
                .map_or(Resolution::Unresolved(Reason::TargetNotIndexed), |index| {
                    self.package_file(package, &index, false, false, Rows::Stem)
                });
        }
        let answer = self.package_file(package, target, false, false, Rows::Stem);
        if let Resolution::Resolved(_) = answer {
            return answer;
        }
        let Some(index) = join_rel(target, "index") else {
            return answer;
        };
        match self.package_file(package, &index, false, false, Rows::Stem) {
            Resolution::Resolved(hit) => Resolution::Resolved(hit),
            _ => answer,
        }
    }

    // A landed path is read as a file, then as a directory. A directory
    // answers through the `main` of its own manifest, read as an entry, then
    // its `index`.
    pub(super) fn landed_file_target(&self, package: &Package, target: &str) -> Resolution {
        match self.package_file(package, target, false, false, Rows::Stem) {
            Resolution::Unresolved(Reason::TargetNotIndexed) => {
                self.directory_entry(package, target)
            }
            answer => answer,
        }
    }

    // A landed path that ends in a separator names a directory, so a
    // same-named sibling file never answers it.
    fn directory_target(&self, package: &Package, rest: &str) -> Resolution {
        let Some(dir) = join_rel(&package.dir, rest) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        self.directory_entry(package, &dir)
    }

    fn directory_entry(&self, package: &Package, dir: &str) -> Resolution {
        let main = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.by_dir.get(dir))
            .and_then(|nested| main_target(nested, dir));
        if let Some((target, dir_mark)) = main {
            let answer = if dir_mark {
                join_rel(&target, "index")
                    .map_or(Resolution::Unresolved(Reason::TargetNotIndexed), |index| {
                        self.package_file(package, &index, false, false, Rows::Stem)
                    })
            } else {
                self.package_file(package, &target, true, false, Rows::Stem)
            };
            match answer {
                Resolution::Resolved(hit) => return Resolution::Resolved(hit),
                // A `main` that names an absent declaration is no entry, so
                // the directory's `index` answers. A declaration file that
                // exists is the entry, and no index stands in for it.
                Resolution::Unresolved(Reason::DeclarationOnlyTarget)
                    if !dir_mark && self.files.contains(target.as_str()) =>
                {
                    return Resolution::Unresolved(Reason::DeclarationOnlyTarget)
                }
                _ => {}
            }
        }
        join_rel(dir, "index").map_or(Resolution::Unresolved(Reason::TargetNotIndexed), |index| {
            self.package_file(package, &index, false, false, Rows::Stem)
        })
    }
}
