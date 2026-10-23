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
//! ambiguous one -- two parts, two class bases, a cycle -- answers no fact.

use std::collections::{HashMap, HashSet};

use super::qualify::{nested_id, Ctx, Qual};
use super::site_types::TransportSite;
use super::sites::written_parts;
use crate::graph::{FragDef, Fragment};

/// One part of one declared type: the file it sits in, its own fragment
/// record, and the types that enclose it.
pub(crate) struct Part<'a> {
    file: &'a str,
    def: &'a FragDef,
    outer: Vec<String>,
}

/// Every part of every type, keyed by the declared type's id.
pub(crate) struct Parts<'a> {
    by_id: HashMap<&'a str, Vec<Part<'a>>>,
}

impl<'a> Parts<'a> {
    pub(super) fn new(fragments: &'a [(String, Fragment)]) -> Parts<'a> {
        let mut by_id: HashMap<&'a str, Vec<Part<'a>>> = HashMap::new();
        for (file, fragment) in fragments {
            for def in &fragment.defs {
                by_id.entry(def.id.as_str()).or_default().push(Part {
                    file: file.as_str(),
                    def,
                    outer: enclosing(&def.namespace, &def.id),
                });
            }
        }
        Parts { by_id }
    }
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
    let Some(group) = parts.by_id.get(id) else {
        return Answer::Absent;
    };
    let declaring: Vec<&Part<'_>> = group.iter().filter(|p| declares(p.def, name)).collect();
    match declaring.as_slice() {
        [one] => return classify(ctx, one, name),
        [] => {}
        _ => return Answer::Declared,
    }
    let bases = class_bases(ctx, group);
    match bases.as_slice() {
        [] => Answer::Absent,
        [one] => walk(ctx, parts, one, name, visited),
        many => over_bases(ctx, parts, many, name, visited),
    }
}

/// The answer for a type whose parts name more than one class base. One
/// declaring base answers; two are ambiguous, so no fact.
fn over_bases(
    ctx: &Ctx<'_>,
    parts: &Parts<'_>,
    bases: &[String],
    name: &str,
    visited: &HashSet<String>,
) -> Answer {
    let mut found: Option<Answer> = None;
    let mut declaring = 0usize;
    for base in bases {
        let answer = walk(ctx, parts, base, name, &mut visited.clone());
        if !matches!(answer, Answer::Absent) {
            declaring += 1;
            found = Some(answer);
        }
    }
    match (declaring, found) {
        (0, _) => Answer::Absent,
        (1, Some(answer)) => answer,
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
    match ctx.qualify(written, part.file, &part.def.namespace, &part.outer) {
        Qual::Catalogue(ty) => Answer::Typed(ty),
        _ => Answer::Declared,
    }
}

/// The distinct class base types the parts of one type name, in part order.
/// A base outside the repository, or an interface, is skipped.
fn class_bases(ctx: &Ctx<'_>, group: &[Part<'_>]) -> Vec<String> {
    let mut bases: Vec<String> = Vec::new();
    for part in group {
        for base in &part.def.bases {
            let Qual::Repo(index) = ctx.qualify(base, part.file, &part.def.namespace, &part.outer)
            else {
                continue;
            };
            let def = ctx.def(index);
            if def.kind != "interface" && !bases.iter().any(|b| b == &def.id) {
                bases.push(def.id.clone());
            }
        }
    }
    bases
}

/// The type names that enclose a declared type, outermost first.
fn enclosing(namespace: &str, id: &str) -> Vec<String> {
    let tail = if namespace.is_empty() {
        id
    } else {
        id.strip_prefix(namespace)
            .and_then(|rest| rest.strip_prefix('.'))
            .unwrap_or(id)
    };
    let mut types: Vec<String> = tail.split('+').map(str::to_string).collect();
    types.pop();
    types
}
