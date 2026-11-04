use crate::graph::{FragUsing, Fragment};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

// The half of C#'s namespace visibility a `using` directive does NOT account
// for: a type declared in an ENCLOSING namespace of the reference site is in
// scope there with no import at all -- `App.Ext.LogExt` is nameable from
// inside `namespace App.Ext.Deep`, and no file has to say so.
//
// Tier (f) needs this because its admission test is the only place in this
// module that asks "is this def visible here" WITHOUT going through the
// ladder (which has walked enclosing namespaces since step 3). Until the
// project model arrived, the repo-wide `global using` pool papered over the
// gap -- one file anywhere in the repo importing the namespace made it
// visible everywhere, its own enclosing-namespace children included. Scoping
// global usings per project removed that accident and left the real rule
// missing, so here it is, stated.
//
// The global namespace is deliberately NOT treated as enclosing: a static
// class declared with no namespace at all would otherwise become a candidate
// at every ref site in the repo at once, which is a far wider change than the
// lexical rule this implements.
pub(super) fn namespace_encloses(outer: &str, inner: &str) -> bool {
    inner
        .strip_prefix(outer)
        .is_some_and(|rest| rest.starts_with('.'))
}

// The whole scoring function, deterministic by construction and with no tie
// left to chance: same namespace as the ref site beats a namespace the file
// merely imports, which beats anything else. The global namespace is `""` on
// BOTH sides here (the extractor records an empty string, never a missing key,
// and `resolve_graph` folds a ref's absent namespace to `""` the same way), so
// it matches itself and correctly scores 3.
pub(super) fn score_candidate(
    def_namespace: &str,
    ref_namespace: &str,
    usings: &HashSet<String>,
) -> u8 {
    if def_namespace == ref_namespace {
        return 3;
    }
    if usings.contains(def_namespace) {
        return 2;
    }
    1
}

/// One file's using/alias context.
pub(super) struct FileContext {
    pub(super) usings: FileUsings,
    /// Every alias in scope anywhere in the file, keyed by alias name. The
    /// ladder reads the per-level map in `usings` instead; this flat map is
    /// for readers that ask only what an alias name could stand for.
    pub(super) aliases: HashMap<String, String>,
}

/// One file's plain using directives, kept two ways, and its alias
/// directives by level.
///
/// C# consults a using directive only while its bare-name lookup stands at
/// the namespace level that declares it, after that level's own types, so the
/// ladder reads the directives grouped by declaring namespace (`at_level`).
/// Compilation-unit directives and every `global using` in scope sit at `""`.
/// Every other reader asks only whether a namespace is imported anywhere in
/// the file and keeps the flat set, which the type dereferences to.
///
/// An alias directive joins the same lookup at its own level, after the
/// level's types and before its plain usings (`alias_at`). At `""` a
/// compilation-unit alias replaces a same-named `global using` alias.
///
/// The same lookup also needs to know which defs the file's project can
/// name at all, since C# only finds a namespace member in a referenced
/// assembly; that per-def answer rides here too (`reaches`), so every
/// caller that hands the ladder a file's usings hands it that file's reach.
#[derive(Default)]
pub(super) struct FileUsings {
    all: HashSet<String>,
    by_level: HashMap<String, BTreeSet<String>>,
    aliases_by_level: HashMap<String, HashMap<String, String>>,
    reach: Option<Arc<[bool]>>,
}

impl FileUsings {
    pub(super) fn insert(&mut self, level: &str, text: &str) {
        self.all.insert(text.to_string());
        self.by_level
            .entry(level.to_string())
            .or_default()
            .insert(text.to_string());
    }

    /// The directives declared at exactly `level`.
    pub(super) fn at_level(&self, level: &str) -> impl Iterator<Item = &str> {
        self.by_level
            .get(level)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    pub(super) fn insert_alias(&mut self, level: &str, alias: &str, target: &str) {
        self.aliases_by_level
            .entry(level.to_string())
            .or_default()
            .insert(alias.to_string(), target.to_string());
    }

    /// The target of the alias `name` declared at exactly `level`.
    pub(super) fn alias_at(&self, level: &str, name: &str) -> Option<&str> {
        self.aliases_by_level
            .get(level)
            .and_then(|aliases| aliases.get(name))
            .map(String::as_str)
    }

    /// `reach[i]` answers `reaches(i)`; shared by every file of one project.
    pub(super) fn set_reach(&mut self, reach: Arc<[bool]>) {
        self.reach = Some(reach);
    }

    /// Whether the file's project can name `def`. Always true with no
    /// project model or for a file no project owns: an ownership answer the
    /// resolver could not compute must never hide a def.
    pub(super) fn reaches(&self, def: usize) -> bool {
        self.reach
            .as_ref()
            .is_none_or(|reach| reach.get(def).copied().unwrap_or(true))
    }
}

impl std::ops::Deref for FileUsings {
    type Target = HashSet<String>;

    fn deref(&self) -> &HashSet<String> {
        &self.all
    }
}

// Every file's own context (local ∪ every `global using` IN SCOPE for it, with
// a local alias shadowing a same-named global one), built once instead of once
// per ref. The main loop needs it for the file it is walking; the
// instance-member veto needs it for a DIFFERENT file -- the one that declares
// the base type it is resolving -- which is why it is a map rather than two
// locals.
//
// "In scope" is a project-model question. A `global using` belongs to the
// COMPILATION that declares it and does not flow across a `ProjectReference`,
// so with a model in hand each file OWNED BY A UNIT is seeded from that unit's
// globals (`by_unit`) and sees nothing another project declared -- an owned
// unit that declared none seeds from nothing at all.
//
// A file NO unit owns is the separate case: there is no compilation to read
// boundaries from, so it falls open to the repo-wide pool, exactly as a resolve
// with no model at all does. That is the documented over-approximation this
// resolver has always used, and it is the only answer that does not silently
// strip a loose file of every global using in the tree.
pub(super) fn build_file_contexts(
    fragments_by_file: &[(String, Fragment)],
    repo_wide: &GlobalUsings,
    by_unit: Option<UnitGlobals<'_>>,
) -> HashMap<String, FileContext> {
    let mut contexts = HashMap::new();
    // The seed for a file whose OWNING unit declared no `global using` at all:
    // built once here so the match below can hand back a reference with the
    // same lifetime as the real pools.
    let empty: GlobalUsings = (HashSet::new(), HashMap::new());
    for (file, frag) in fragments_by_file {
        let seed = match by_unit {
            Some((unit_of_file, by_unit)) => match unit_of_file.get(file).copied().flatten() {
                Some(u) => by_unit.get(&u).unwrap_or(&empty),
                None => repo_wide,
            },
            None => repo_wide,
        };
        let mut usings = FileUsings::default();
        for text in &seed.0 {
            usings.insert("", text);
        }
        for (alias, target) in &seed.1 {
            usings.insert_alias("", alias, target);
        }
        let mut aliases = seed.1.clone();
        for u in &frag.usings {
            match u {
                FragUsing::Alias {
                    alias,
                    target,
                    namespace,
                    ..
                } => {
                    aliases.insert(alias.clone(), target.clone());
                    usings.insert_alias(namespace, alias, target);
                }
                FragUsing::Plain {
                    text, namespace, ..
                } => {
                    usings.insert(namespace, text);
                }
            }
        }
        contexts.insert(file.clone(), FileContext { usings, aliases });
    }
    contexts
}

// ---------------------------------------------------------------------------
// Global usings/aliases.
// ---------------------------------------------------------------------------

/// The per-unit half of the `global using` picture, as `build_file_contexts`
/// takes it: which unit owns each file, and each unit's own pool.
type UnitGlobals<'a> = (
    &'a HashMap<String, Option<usize>>,
    &'a HashMap<usize, GlobalUsings>,
);

/// One pool of `global using` facts: the plain namespaces, and the aliases
/// keyed by alias name. Used both repo-wide and per project unit.
type GlobalUsings = (HashSet<String>, HashMap<String, String>);

// Every `global using` in the fragment set, collected twice over the same
// single pass: once repo-wide (what a resolve with no project model uses, and
// what a file no project owns falls back to) and once per owning unit (what a
// resolve WITH a model uses, because a global using is a per-compilation fact).
//
// A file whose `unit_of_file` entry is absent or `None` contributes to the
// repo-wide pool only: its globals are real, but there is no project to
// attribute them to, and inventing one would leak them into whichever project
// happened to be nearest.
pub(super) fn collect_global_usings_by_unit(
    fragments_by_file: &[(String, Fragment)],
    unit_of_file: &HashMap<String, Option<usize>>,
) -> (GlobalUsings, HashMap<usize, GlobalUsings>) {
    let mut repo_wide: GlobalUsings = (HashSet::new(), HashMap::new());
    let mut by_unit: HashMap<usize, GlobalUsings> = HashMap::new();
    for (file, frag) in fragments_by_file {
        let unit = unit_of_file.get(file).copied().flatten();
        for u in &frag.usings {
            match u {
                FragUsing::Alias {
                    alias,
                    target,
                    global,
                    ..
                } => {
                    if *global {
                        // First global alias for a given name wins -- NOT
                        // last-wins. `entry(..).or_insert(..)` only writes on a
                        // vacant slot. The per-unit pools apply the same rule
                        // within their own scope, so a unit's own first
                        // declaration wins there even if some other unit
                        // declared that alias earlier in file order.
                        repo_wide
                            .1
                            .entry(alias.clone())
                            .or_insert_with(|| target.clone());
                        if let Some(idx) = unit {
                            by_unit
                                .entry(idx)
                                .or_default()
                                .1
                                .entry(alias.clone())
                                .or_insert_with(|| target.clone());
                        }
                    }
                }
                FragUsing::Plain { text, global, .. } => {
                    if *global {
                        repo_wide.0.insert(text.clone());
                        if let Some(idx) = unit {
                            by_unit.entry(idx).or_default().0.insert(text.clone());
                        }
                    }
                }
            }
        }
    }
    (repo_wide, by_unit)
}
