//! The receiver lookup for a name the walked file does not declare.
//!
//! A call may read a field or property that another part of the same partial
//! type declares, or one that a repository class on the type's class-base
//! chain declares. The fragments already hold each part's declarations with
//! their written types and its direct base names, so the lookup reads those
//! and nothing else.
//!
//! The lookup is deliberately narrow: the first type that declares the name
//! answers, a declaration the lookup cannot type answers no fact, and an
//! ambiguous one -- two parts, a cycle, or parts that name two different
//! class bases -- answers no fact. A type whose parts name two different class
//! bases is not valid C#, so the lookup refuses it before it reads what any
//! part declares.

use std::collections::{HashMap, HashSet};

use super::qualify::{nested_id, Ctx, Qual};
use super::site_types::TransportSite;
use super::sites::written_parts;
use crate::graph::{FragDef, Fragment};

/// One part of one declared type: the file it sits in, its own fragment
/// record, the types that enclose it, and the types a written name inside it
/// qualifies in.
pub(crate) struct Part<'a> {
    file: &'a str,
    def: &'a FragDef,
    outer: Vec<String>,
    scope: Vec<String>,
}

/// Every part of every type, keyed by the declared type's id.
pub(crate) struct Parts<'a> {
    by_id: HashMap<&'a str, Vec<Part<'a>>>,
}

impl<'a> Parts<'a> {
    /// The parts of the type `id` declares, in fragment order.
    pub(super) fn of(&self, id: &str) -> Option<&[Part<'a>]> {
        self.by_id.get(id).map(Vec::as_slice)
    }

    pub(super) fn new(fragments: &'a [(String, Fragment)]) -> Parts<'a> {
        let mut by_id: HashMap<&'a str, Vec<Part<'a>>> = HashMap::new();
        for (file, fragment) in fragments {
            for def in &fragment.defs {
                by_id.entry(def.id.as_str()).or_default().push(Part {
                    file: file.as_str(),
                    def,
                    outer: enclosing(&def.namespace, &def.id),
                    scope: scope_of(&def.namespace, &def.id),
                });
            }
        }
        Parts { by_id }
    }
}

/// What the parts of one type say about its class bases.
pub(super) enum ClassBase {
    /// No part names a repository class base.
    None,
    /// Every part that names one names the same repository class base.
    One(String),
    /// The parts name two or more different repository class bases, each
    /// listed once. The receiver lookup refuses a type whose parts disagree;
    /// the type scope still reads the nested types of every named base,
    /// because the compiler binds a member name through all of them.
    Conflict(Vec<String>),
}

/// What one type on the class-base chain says about the name.
enum Answer {
    /// The name is declared with a type that qualifies to this catalogue type.
    Typed(&'static str),
    /// The name is declared with no usable type, or more than one part
    /// declares it: no fact, and the chain stops here.
    Declared,
    /// No part of the type declares the name.
    Absent,
}

/// The catalogue type that types `name` for a call inside `site`, when the
/// walked file does not declare it.
pub(super) fn lookup(
    ctx: &Ctx<'_>,
    parts: &Parts<'_>,
    site: &TransportSite,
    name: &str,
) -> Option<&'static str> {
    let mut visited: HashSet<String> = HashSet::new();
    for depth in (1..=site.outer_types.len()).rev() {
        let id = nested_id(
            &site.namespace,
            &site.outer_types[..depth - 1],
            &site.outer_types[depth - 1],
        );
        match walk(ctx, parts, &id, name, &mut visited) {
            Answer::Typed(ty) => return Some(ty),
            Answer::Declared => return None,
            Answer::Absent => {}
        }
    }
    None
}

/// What `id` and its class-base chain say about `name`.
fn walk(
    ctx: &Ctx<'_>,
    parts: &Parts<'_>,
    id: &str,
    name: &str,
    visited: &mut HashSet<String>,
) -> Answer {
    if !visited.insert(id.to_string()) {
        return Answer::Declared;
    }
    let Some(group) = parts.of(id) else {
        return Answer::Absent;
    };
    let base = match class_base(ctx, group) {
        ClassBase::Conflict(_) => return Answer::Declared,
        ClassBase::None => None,
        ClassBase::One(base) => Some(base),
    };
    let declaring: Vec<&Part<'_>> = group.iter().filter(|p| declares(p.def, name)).collect();
    match declaring.as_slice() {
        [one] => classify(ctx, one, name),
        [] => match base {
            None => Answer::Absent,
            Some(base) => walk(ctx, parts, &base, name, visited),
        },
        _ => Answer::Declared,
    }
}

/// Whether one part declares `name` as a field or a property.
fn declares(def: &FragDef, name: &str) -> bool {
    def.fields.iter().any(|n| n == name) || def.properties.iter().any(|n| n == name)
}

/// The type one declaring part records for the name.
fn classify(ctx: &Ctx<'_>, part: &Part<'_>, name: &str) -> Answer {
    let Some(fact) = part
        .def
        .field_types
        .get(name)
        .or_else(|| part.def.property_types.get(name))
    else {
        return Answer::Declared;
    };
    let written = fact.qualified_type.as_deref().unwrap_or(&fact.type_name);
    let (base, _) = written_parts(written);
    if part.def.type_params.contains(&base) {
        return Answer::Declared;
    }
    match ctx.qualify(written, part.file, &part.def.namespace, &part.scope) {
        Qual::Catalogue(ty) => Answer::Typed(ty),
        _ => Answer::Declared,
    }
}

/// What the parts of one type say about its class bases. A base name
/// qualifies in the file, the namespace and the enclosing types of the part
/// that writes it. A base outside the repository, one that qualifies to more
/// than one type, and an interface are skipped, and one type counts once
/// however many parts or spellings name it.
pub(super) fn class_base(ctx: &Ctx<'_>, group: &[Part<'_>]) -> ClassBase {
    let mut bases: Vec<&str> = Vec::new();
    for part in group {
        for base in &part.def.bases {
            let Qual::Repo(index) = ctx.qualify(base, part.file, &part.def.namespace, &part.outer)
            else {
                continue;
            };
            let def = ctx.def(index);
            if def.kind == "interface" || bases.contains(&def.id.as_str()) {
                continue;
            }
            bases.push(def.id.as_str());
        }
    }
    match bases.as_slice() {
        [] => ClassBase::None,
        [one] => ClassBase::One((*one).to_string()),
        _ => ClassBase::Conflict(bases.iter().map(|base| (*base).to_string()).collect()),
    }
}

/// The type names that enclose a declared type, outermost first.
fn enclosing(namespace: &str, id: &str) -> Vec<String> {
    let mut types: Vec<String> = tail(namespace, id).split('+').map(str::to_string).collect();
    types.pop();
    types
}

/// The type names a written name inside the declared type qualifies in: its
/// enclosing types, outermost first, and then the declared type itself.
fn scope_of(namespace: &str, id: &str) -> Vec<String> {
    tail(namespace, id).split('+').map(str::to_string).collect()
}

/// The part of a def id that names the type and its enclosing types.
fn tail<'a>(namespace: &str, id: &'a str) -> &'a str {
    if namespace.is_empty() {
        id
    } else {
        id.strip_prefix(namespace)
            .and_then(|rest| rest.strip_prefix('.'))
            .unwrap_or(id)
    }
}
