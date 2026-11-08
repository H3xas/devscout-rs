use std::collections::HashSet;

use super::config::ModuleConfig;
use super::disclosure::Reason;
use super::modes::{Mode, ModuleKind};
use super::package_map::{self, MapMatch, MapTarget};
use super::packages::Package;
use super::{
    alias_targets, dir_of, extension_of, join_rel, join_written, main_target, resolve_specifier,
    scope_for, TsAliasScopes,
};

#[derive(Clone, Copy)]
pub(super) enum Usage {
    Import,
    Require,
}

impl Usage {
    fn condition(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Require => "require",
        }
    }
}

pub(super) enum Resolution {
    Resolved(String),
    Unresolved(Reason),
    LegacyExternal,
}

/// A package reached through `node_modules` is probed once for TypeScript
/// sources and once for JavaScript output; a self-name or `imports` lookup
/// keeps the manifest order of its targets.
#[derive(Clone, Copy)]
pub(super) enum Passes {
    One,
    Two,
}

#[derive(Clone, Copy)]
enum Pass {
    Typescript,
    Javascript,
}

/// A package-map target keeps the exact name the manifest writes, because
/// TypeScript never puts a sibling in its place. Every other lookup takes the
/// replacement row of the name's JavaScript twin.
#[derive(Clone, Copy)]
pub(super) enum Rows {
    Stem,
    Written,
}

/// Whether a subpath is read as its source writes it, or after the
/// `node_modules` join rewrote it. A landed path reads a directory by
/// TypeScript's directory-entry rules, not by the file-first row of a written
/// subpath.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Written,
    Landed,
}

enum Walk {
    Resolved(String),
    Stopped(Reason),
    Missing(Reason),
}

impl From<Walk> for Resolution {
    fn from(walk: Walk) -> Self {
        match walk {
            Walk::Resolved(hit) => Resolution::Resolved(hit),
            Walk::Stopped(reason) | Walk::Missing(reason) => Resolution::Unresolved(reason),
        }
    }
}

pub(super) struct Resolver<'a> {
    pub files: &'a HashSet<&'a str>,
    pub alias: &'a TsAliasScopes,
    pub config: &'a ModuleConfig,
}

impl Resolver<'_> {
    pub fn static_usage(&self, file: &str) -> Usage {
        let Some(scope) = self.config.mode(file) else {
            return Usage::Import;
        };
        match scope.mode {
            Mode::Node16 | Mode::NodeNext => self.file_format(file),
            Mode::Bundler => {
                if self.bundler_common_js(scope.module_kind, file) {
                    Usage::Require
                } else {
                    Usage::Import
                }
            }
            _ => Usage::Import,
        }
    }

    /// The condition an `import()` takes. A bundler scope keeps `import` for
    /// the node and preserve module kinds; otherwise the emit format of the
    /// file decides, and a `CommonJS` format takes `require`.
    pub fn dynamic_usage(&self, file: &str) -> Usage {
        let Some(scope) = self.config.mode(file) else {
            return Usage::Import;
        };
        if scope.mode != Mode::Bundler {
            return Usage::Import;
        }
        if matches!(scope.module_kind, ModuleKind::Node | ModuleKind::Preserve) {
            return Usage::Import;
        }
        // Every module kind that is neither an ES one nor a node or preserve
        // one emits below ES2015, so its `import()` becomes `require`.
        let common_js = if file.ends_with(".mts") || file.ends_with(".mjs") {
            false
        } else if file.ends_with(".cts") || file.ends_with(".cjs") {
            true
        } else {
            matches!(scope.module_kind, ModuleKind::CommonJs | ModuleKind::Other)
        };
        if common_js {
            Usage::Require
        } else {
            Usage::Import
        }
    }

    // A file is CommonJS when its extension says so, or when the module kind
    // of the scope gives that format to every other file.
    fn bundler_common_js(&self, kind: ModuleKind, file: &str) -> bool {
        if file.ends_with(".mts") || file.ends_with(".mjs") {
            return false;
        }
        if file.ends_with(".cts") || file.ends_with(".cjs") {
            return true;
        }
        kind == ModuleKind::CommonJs
    }

    fn file_format(&self, file: &str) -> Usage {
        if file.ends_with(".mts") || file.ends_with(".mjs") {
            return Usage::Import;
        }
        if file.ends_with(".cts") || file.ends_with(".cjs") {
            return Usage::Require;
        }
        let package = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.nearest(file));
        if package.and_then(|pkg| pkg.module_type.as_deref()) == Some("module") {
            Usage::Import
        } else {
            Usage::Require
        }
    }

    pub fn resolve(&self, file: &str, spec: &str, usage: Usage) -> Resolution {
        let Some(scope) = self.config.mode(file) else {
            return resolve_specifier(file, spec, self.files, self.alias)
                .map_or(Resolution::LegacyExternal, Resolution::Resolved);
        };
        if scope.mode == Mode::Classic {
            return resolve_specifier(file, spec, self.files, self.alias)
                .map_or(Resolution::LegacyExternal, Resolution::Resolved);
        }
        if matches!(scope.mode, Mode::Node16 | Mode::NodeNext)
            && self
                .config
                .packages
                .as_ref()
                .is_some_and(|packages| packages.nearest_refused(file))
        {
            return Resolution::Unresolved(Reason::ConfigurationRefused);
        }
        if spec.starts_with('.') {
            return self.relative(file, spec, scope.mode, usage);
        }
        let aliases = scope_for(file, self.alias);
        let targets = alias_targets(spec, &aliases.aliases);
        let matched = !targets.is_empty();
        let strict =
            matches!(scope.mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import);
        for candidate in targets.into_iter().flatten() {
            if let Some(target) = self.probe(&candidate, !strict, strict, Rows::Stem) {
                return Resolution::Resolved(target);
            }
        }
        if !matched {
            if let Some(base) = &aliases.base_url_dir {
                if let Some(path) = join_written(base, spec) {
                    if let Some(target) = self.probe(&path, !strict, strict, Rows::Stem) {
                        return Resolution::Resolved(target);
                    }
                }
            }
        }
        if spec.starts_with('#') && scope.mode != Mode::Node10 {
            return self.package_import(file, spec, scope.mode, usage);
        }
        if spec.contains(':') {
            return Resolution::Unresolved(Reason::BarePackageOutsideWorkspace);
        }
        let (name, subpath) = package_name(spec);
        if scope.mode != Mode::Node10 {
            if let Some(own) = self
                .config
                .packages
                .as_ref()
                .and_then(|packages| packages.nearest(file))
            {
                if own.name.as_deref() == Some(name.as_str()) && own.exports.is_some() {
                    return self.package_target(
                        own,
                        &subpath,
                        scope.mode,
                        usage,
                        &scope.custom_conditions,
                        Passes::One,
                    );
                }
            }
        }
        let Some(workspace) = self
            .config
            .workspaces
            .as_ref()
            .and_then(|workspaces| workspaces.nearest(file))
        else {
            return Resolution::Unresolved(Reason::BarePackageOutsideWorkspace);
        };
        if workspace.refused {
            return Resolution::Unresolved(Reason::ConfigurationRefused);
        }
        let Some(members) = workspace.members.get(&name) else {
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
        self.member_target(
            workspace,
            package,
            spec,
            scope.mode,
            usage,
            &scope.custom_conditions,
        )
    }

    fn relative(&self, file: &str, spec: &str, mode: Mode, usage: Usage) -> Resolution {
        let Some(path) = join_written(dir_of(file), spec) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        let strict =
            matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import);
        if names_directory(spec) {
            return match self.probe_directory(&path) {
                Some(hit) if !strict => Resolution::Resolved(hit),
                Some(_) => Resolution::Unresolved(Reason::DirectoryImportNotAllowed),
                None => Resolution::Unresolved(Reason::TargetNotIndexed),
            };
        }
        self.relative_path(&path, strict)
    }

    // An `imports` target in the relative form follows the rules of a relative
    // import whose base is the package directory. `join_written` changes `\`
    // first, as TypeScript does before it looks the target up.
    fn relative_import(&self, package_dir: &str, target: &str, strict: bool) -> Resolution {
        let Some(path) = join_written(package_dir, target) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        self.relative_path(&path, strict)
    }

    fn relative_path(&self, path: &str, strict: bool) -> Resolution {
        if !strict {
            return self.probe(path, true, false, Rows::Stem).map_or(
                Resolution::Unresolved(Reason::TargetNotIndexed),
                Resolution::Resolved,
            );
        }
        if !extension_of(path).is_empty() {
            return self.probe(path, false, true, Rows::Stem).map_or(
                Resolution::Unresolved(Reason::TargetNotIndexed),
                Resolution::Resolved,
            );
        }
        Resolution::Unresolved(self.esm_refusal(path))
    }

    // The reason an ESM lookup refuses a target that the CommonJS lookup
    // would reach as a file or as a directory.
    fn esm_refusal(&self, path: &str) -> Reason {
        if self.probe_file(path, false, Rows::Stem).is_some() {
            Reason::EsmExtensionRequired
        } else if self.probe_directory(path).is_some() {
            Reason::DirectoryImportNotAllowed
        } else {
            Reason::TargetNotIndexed
        }
    }

    fn package_import(&self, file: &str, spec: &str, mode: Mode, usage: Usage) -> Resolution {
        let Some(package) = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.nearest(file))
        else {
            return Resolution::Unresolved(Reason::ImportsSpecifierNotMatched);
        };
        let Some(map) = &package.imports else {
            return Resolution::Unresolved(Reason::ImportsSpecifierNotMatched);
        };
        let conditions = &self
            .config
            .mode(file)
            .expect("declared file")
            .custom_conditions;
        self.map_target(
            package,
            package_map::imports(map, spec, usage.condition(), mode, conditions),
            true,
            matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import),
            Passes::One,
        )
    }

    pub(super) fn package_target(
        &self,
        package: &Package,
        subpath: &str,
        mode: Mode,
        usage: Usage,
        conditions: &[String],
        passes: Passes,
    ) -> Resolution {
        if mode != Mode::Node10 {
            if let Some(map) = &package.exports {
                return self.map_target(
                    package,
                    package_map::exports(map, subpath, usage.condition(), mode, conditions),
                    false,
                    matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import),
                    passes,
                );
            }
        }
        self.no_map_target(package, subpath, mode, usage, Origin::Written)
    }

    // A member without an `exports` map, in every mode, and any member in
    // node10, joins the subpath to the member directory.
    pub(super) fn no_map_target(
        &self,
        package: &Package,
        subpath: &str,
        mode: Mode,
        usage: Usage,
        origin: Origin,
    ) -> Resolution {
        if matches!(mode, Mode::Node16 | Mode::NodeNext) && matches!(usage, Usage::Import) {
            return if subpath == "." {
                match origin {
                    Origin::Written => self.esm_root(package),
                    Origin::Landed => self.esm_landed_root(package),
                }
            } else {
                self.esm_subpath(package, subpath, origin)
            };
        }
        let path = if subpath == "." {
            package.main.as_deref().unwrap_or("index")
        } else {
            subpath.strip_prefix("./").unwrap_or(subpath)
        };
        let joined = join_written(&package.dir, path);
        let Some(target) = joined else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        match origin {
            Origin::Written => self.package_file(package, &target, true, false, Rows::Stem),
            Origin::Landed => self.landed_file_target(package, &target),
        }
    }

    // A `type: module` package reads its `main` by ESM rules and any other
    // package by CommonJS rules. A root whose `main` reaches nothing still
    // has its `index.js`; a subpath has no such fallback.
    fn esm_root(&self, package: &Package) -> Resolution {
        let mut reason = Reason::TargetNotIndexed;
        if let Some(target) = entry_main(package).and_then(|main| join_written(&package.dir, main))
        {
            if is_declaration(&target) && self.files.contains(target.as_str()) {
                return Resolution::Unresolved(Reason::DeclarationOnlyTarget);
            }
            let answer = if is_module(package) {
                self.written_entry(package, &target)
            } else {
                self.package_file(package, &target, true, false, Rows::Stem)
            };
            match answer {
                Resolution::Resolved(hit) => return Resolution::Resolved(hit),
                Resolution::Unresolved(found) => reason = found,
                Resolution::LegacyExternal => {}
            }
        }
        let Some(index) = join_rel(&package.dir, "index.js") else {
            return Resolution::Unresolved(reason);
        };
        match self.written_entry(package, &index) {
            Resolution::Resolved(hit) => Resolution::Resolved(hit),
            _ => Resolution::Unresolved(reason),
        }
    }

    pub(super) fn esm_subpath(
        &self,
        package: &Package,
        subpath: &str,
        origin: Origin,
    ) -> Resolution {
        let Some(target) = join_written(&package.dir, subpath) else {
            return Resolution::Unresolved(Reason::TargetNotIndexed);
        };
        // A subpath that ends in `/` writes no extension, so only a nested
        // manifest can answer it.
        let refused = if subpath.ends_with('/') {
            Resolution::Unresolved(self.esm_refusal(&target))
        } else {
            match self.written_entry(package, &target) {
                Resolution::Resolved(hit) => return Resolution::Resolved(hit),
                refused => refused,
            }
        };
        self.nested_main(&target, origin)
            .map_or(refused, Resolution::Resolved)
    }

    // A directory under an ESM subpath answers only through the `main` of its
    // own manifest, read by that manifest's `type`; it has no index. A landed
    // path reads that `main` by directory rules, so a `main` that names a
    // directory still answers with its own index.
    fn nested_main(&self, dir: &str, origin: Origin) -> Option<String> {
        let nested = self.config.packages.as_ref()?.by_dir.get(dir)?;
        let (target, dir_mark) = main_target(nested, dir)?;
        if is_module(nested) {
            // A normalized path keeps TypeScript's directory marker, and an ES
            // module has no directory entry. A written path keeps its old
            // answer.
            if dir_mark && origin == Origin::Landed {
                return None;
            }
            match self.written_entry(nested, &target) {
                Resolution::Resolved(hit) => Some(hit),
                _ => None,
            }
        } else if origin == Origin::Landed {
            if dir_mark {
                join_rel(&target, "index")
                    .and_then(|index| self.probe_file(&index, false, Rows::Stem))
            } else {
                self.probe(&target, true, false, Rows::Stem)
            }
        } else {
            self.probe_file(&target, false, Rows::Stem)
        }
    }

    // An ESM entry is the name its manifest or specifier writes. Without a
    // supported extension it gains none, and no `outDir` mapping supplies one.
    pub(super) fn written_entry(&self, package: &Package, target: &str) -> Resolution {
        if supported_target_extension(target) {
            self.package_file(package, target, false, true, Rows::Stem)
        } else {
            Resolution::Unresolved(self.esm_refusal(target))
        }
    }

    fn map_target(
        &self,
        package: &Package,
        selected: MapMatch,
        imports: bool,
        strict: bool,
        passes: Passes,
    ) -> Resolution {
        match selected {
            MapMatch::NotMatched => Resolution::Unresolved(if imports {
                Reason::ImportsSpecifierNotMatched
            } else {
                Reason::ExportsSubpathNotMatched
            }),
            MapMatch::NoCondition => Resolution::Unresolved(Reason::NoMatchingCondition),
            MapMatch::Targets(targets) => match passes {
                Passes::One => self
                    .walk(package, &targets, imports, strict, Pass::Javascript)
                    .into(),
                Passes::Two => {
                    let mut last = Reason::TargetNotIndexed;
                    for pass in [Pass::Typescript, Pass::Javascript] {
                        match self.walk(package, &targets, imports, strict, pass) {
                            Walk::Resolved(hit) => return Resolution::Resolved(hit),
                            Walk::Stopped(reason) => return Resolution::Unresolved(reason),
                            Walk::Missing(reason) => last = reason,
                        }
                    }
                    Resolution::Unresolved(last)
                }
            },
        }
    }

    // Each target is tried in manifest order. A missing target lets the next
    // one run; a declaration file the index holds ends the walk, because
    // TypeScript has no implementation target after it.
    fn walk(
        &self,
        package: &Package,
        targets: &[MapTarget],
        imports: bool,
        strict: bool,
        pass: Pass,
    ) -> Walk {
        let mut last = Reason::TargetNotIndexed;
        for target in targets {
            if imports && is_relative_import_target(&target.written) {
                match self.relative_import(&package.dir, &target.substituted, strict) {
                    Resolution::Resolved(hit) => return Walk::Resolved(hit),
                    Resolution::Unresolved(reason) => last = reason,
                    Resolution::LegacyExternal => {}
                }
                continue;
            }
            if !target.substituted.starts_with("./") {
                if imports && self.names_workspace_member(package, &target.substituted) {
                    return Walk::Stopped(Reason::TargetNotIndexed);
                }
                continue;
            }
            let Some(path) = join_written(&package.dir, &target.substituted) else {
                continue;
            };
            if is_declaration(&path) {
                if self.files.contains(path.as_str()) {
                    return Walk::Stopped(Reason::DeclarationOnlyTarget);
                }
                last = Reason::TargetNotIndexed;
                continue;
            }
            match pass {
                Pass::Typescript if supported_target_extension(&path) => {
                    match self.probe_typescript(&path) {
                        Some(hit) => return Walk::Resolved(hit),
                        None => last = Reason::TargetNotIndexed,
                    }
                }
                Pass::Typescript => last = Reason::TargetNotIndexed,
                Pass::Javascript if supported_target_extension(&path) => {
                    match self.package_file(package, &path, false, strict, Rows::Written) {
                        Resolution::Resolved(hit) => return Walk::Resolved(hit),
                        Resolution::Unresolved(reason) => last = reason,
                        Resolution::LegacyExternal => {}
                    }
                }
                Pass::Javascript if self.files.contains(path.as_str()) => {
                    return Walk::Resolved(path);
                }
                Pass::Javascript => last = Reason::TargetNotIndexed,
            }
        }
        Walk::Missing(last)
    }

    fn names_workspace_member(&self, package: &Package, spec: &str) -> bool {
        let (name, _) = package_name(spec);
        self.config
            .workspaces
            .as_ref()
            .and_then(|workspaces| workspaces.nearest(&format!("{}/package.json", package.dir)))
            .is_some_and(|workspace| workspace.members.contains_key(&name))
    }

    fn probe_typescript(&self, path: &str) -> Option<String> {
        let extension = extension_of(path);
        if is_typescript_extension(extension) {
            return self.files.contains(path).then(|| path.to_string());
        }
        let stem = match extension {
            "" => path,
            ".js" | ".jsx" | ".mjs" | ".cjs" => &path[..path.len() - extension.len()],
            _ => return None,
        };
        let candidates: &[&str] = match extension {
            ".js" => &[".ts", ".tsx"],
            ".jsx" => &[".tsx", ".ts"],
            ".mjs" => &[".mts"],
            ".cjs" => &[".cts"],
            "" => &[".ts", ".tsx"],
            _ => return None,
        };
        candidates.iter().find_map(|suffix| {
            let candidate = format!("{stem}{suffix}");
            self.files.contains(candidate.as_str()).then_some(candidate)
        })
    }

    pub(super) fn package_file(
        &self,
        package: &Package,
        target: &str,
        directory: bool,
        strict: bool,
        rows: Rows,
    ) -> Resolution {
        if let Some(hit) = self
            .config
            .build_outputs
            .as_ref()
            .and_then(|outputs| outputs.source(&package.dir, target, self.files))
        {
            return Resolution::Resolved(hit);
        }
        if let Some(hit) = self.probe(target, directory, strict, rows) {
            return Resolution::Resolved(hit);
        }
        if is_declaration(target) {
            return Resolution::Unresolved(Reason::DeclarationOnlyTarget);
        }
        if self
            .config
            .build_outputs
            .as_ref()
            .is_some_and(|outputs| outputs.covers(&package.dir, target))
        {
            return Resolution::Unresolved(Reason::BuildOutputWithoutSourceMapping);
        }
        Resolution::Unresolved(Reason::TargetNotIndexed)
    }

    fn probe(&self, path: &str, directory: bool, strict: bool, rows: Rows) -> Option<String> {
        self.probe_file(path, strict, rows)
            .or_else(|| directory.then(|| self.probe_directory(path)).flatten())
    }

    // A declaration name is not a candidate, so it answers no file before any
    // row runs.
    fn probe_file(&self, path: &str, strict: bool, rows: Rows) -> Option<String> {
        if is_declaration(path) {
            return None;
        }
        let extension = extension_of(path);
        if is_typescript_extension(extension) {
            if matches!(rows, Rows::Written) {
                return self.files.contains(path).then(|| path.to_string());
            }
            return self.probe_stem(path, extension);
        }
        if strict && !is_javascript_extension(extension) {
            return self.files.contains(path).then(|| path.to_string());
        }
        let candidates: &[&str] = match extension {
            ".js" => &[".ts", ".tsx", ".js", ".jsx"],
            ".jsx" => &[".tsx", ".ts", ".jsx", ".js"],
            ".mjs" => &[".mts", ".mjs"],
            ".cjs" => &[".cts", ".cjs"],
            "" => &[".ts", ".tsx", ".js", ".jsx"],
            _ => &[".ts", ".tsx", ".js", ".jsx", extension],
        };
        let stem = if extension.is_empty() || !is_javascript_extension(extension) {
            path
        } else {
            &path[..path.len() - extension.len()]
        };
        for suffix in candidates {
            let candidate = if *suffix == extension && !extension.is_empty() && stem == path {
                path.to_string()
            } else {
                format!("{stem}{suffix}")
            };
            if !is_declaration(&candidate) && self.files.contains(candidate.as_str()) {
                return Some(candidate);
            }
        }
        None
    }

    /// The replacement row TypeScript 5.9.3 applies to a TypeScript-extension
    /// name: the name's own extension, then the JavaScript twin's row.
    fn probe_stem(&self, path: &str, extension: &str) -> Option<String> {
        let stem = &path[..path.len() - extension.len()];
        let candidates: &[&str] = match extension {
            ".ts" => &[".ts", ".tsx", ".js", ".jsx"],
            ".tsx" => &[".tsx", ".ts", ".jsx", ".js"],
            ".mts" => &[".mts", ".mjs"],
            _ => &[".cts", ".cjs"],
        };
        candidates.iter().find_map(|suffix| {
            let candidate = format!("{stem}{suffix}");
            self.files.contains(candidate.as_str()).then_some(candidate)
        })
    }

    fn probe_directory(&self, path: &str) -> Option<String> {
        if let Some(package) = self
            .config
            .packages
            .as_ref()
            .and_then(|packages| packages.by_dir.get(path))
        {
            if let Some(main) = entry_main(package) {
                if let Some(candidate) = join_written(path, main) {
                    if let Some(hit) = self.probe_file(&candidate, false, Rows::Stem) {
                        return Some(hit);
                    }
                }
            }
        }
        join_rel(path, "index").and_then(|index| self.probe_file(&index, false, Rows::Stem))
    }
}

// TypeScript's `pathIsRelative` matches `.` and `..`, and a leading `.\` or
// `..\`. An `imports` target in that form goes to a module lookup from the
// package directory. A target that starts with `../`, `/` or a drive root does
// not, so the walk leaves it alone.
fn is_relative_import_target(target: &str) -> bool {
    target == "." || target == ".." || target.starts_with(".\\") || target.starts_with("..\\")
}

fn is_typescript_extension(extension: &str) -> bool {
    matches!(extension, ".ts" | ".tsx" | ".mts" | ".cts")
}

fn is_javascript_extension(extension: &str) -> bool {
    matches!(extension, ".js" | ".jsx" | ".mjs" | ".cjs")
}

// TypeScript reads a relative name whose last segment is `.` or `..` as a
// directory, so a same-named sibling file never answers it.
fn names_directory(spec: &str) -> bool {
    let relative = matches!(spec, "." | "..") || spec.starts_with("./") || spec.starts_with("../");
    relative
        && matches!(
            spec.rsplit('/').find(|segment| !segment.is_empty()),
            Some("." | "..")
        )
}

pub(super) fn entry_main(package: &Package) -> Option<&str> {
    package.main.as_deref().filter(|main| !main.is_empty())
}

pub(super) fn is_module(package: &Package) -> bool {
    package.module_type.as_deref() == Some("module")
}

// TypeScript takes a package-map target as the exact name the manifest writes.
// A target with no suffix, or with one it does not recognize, can only match
// that indexed entry; it never gains a source or output extension.
fn supported_target_extension(path: &str) -> bool {
    let extension = extension_of(path);
    is_typescript_extension(extension) || is_javascript_extension(extension)
}

pub(super) fn is_declaration(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|suffix| path.ends_with(suffix))
}

pub(super) fn package_name(spec: &str) -> (String, String) {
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

#[cfg(test)]
mod tests;
