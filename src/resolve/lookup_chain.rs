use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::extract::lookup_facts::is_respelled;
use crate::extract::own_member_calls::plain_name;
use crate::graph::FragRef;
use crate::project::ProjectModel;

use super::index::DefIndex;
use super::ladder::{resolve_ref, type_candidate, Resolution, Via};
use super::scope::FileContext;

/// The lookup chains of the types that names without a receiver start from,
/// each built once for the graph.
///
/// Here an unknown is never read as agreement: a base that is not certain
/// counts as one this index does not hold, and a type whose declarations may
/// be several types makes the whole chain unproven.
pub(super) struct LookupChains<'g> {
    pub(super) index: &'g DefIndex,
    pub(super) contexts: &'g HashMap<String, FileContext>,
    model: Option<&'g ProjectModel>,
    /// The plain names of the types that some declaration writes, or puts into
    /// a namespace or a type that it writes, with `@` or an escape. The index
    /// holds the two spellings as two types.
    respelled_types: HashSet<Cow<'g, str>>,
    chains: HashMap<usize, Rc<LookupChain>>,
    bases: RefCell<HashMap<usize, Rc<[Option<usize>]>>>,
}

pub(super) struct LookupChain {
    /// The type, then every base its member lookup reads, nearest first.
    pub(super) types: Vec<usize>,
    /// Whether each type of the chain is certainly one type with the bases
    /// the chain gives it.
    pub(super) proven: bool,
    /// Whether some type can have a base this index does not hold and whose
    /// members the lookup would read.
    pub(super) unread: bool,
    /// The first type that can have a member this index does not hold.
    open_at: Option<usize>,
    /// The plain names of the members spelled with `@` or an escape.
    respelled: HashSet<String>,
    interface: bool,
}

impl LookupChain {
    /// Whether nothing unknown stands before the type at `at`, so that a name
    /// first found there has no nearer declaration.
    pub(super) fn is_first_at(&self, at: usize) -> bool {
        at == 0 || (self.open_at.is_none_or(|open| open >= at) && !(self.interface && self.unread))
    }

    /// Whether some type of the chain can have a member this index does not
    /// hold, its own or one of a base outside the index.
    pub(super) fn may_hold_more(&self) -> bool {
        self.open_at.is_some() || self.unread
    }

    /// Whether `member` and a name of the chain are one identifier in two
    /// spellings, which the index holds as two names.
    pub(super) fn respells(&self, member: &str) -> bool {
        is_respelled(member) || self.respelled.contains(member)
    }
}

impl<'g> LookupChains<'g> {
    pub(super) fn new(
        index: &'g DefIndex,
        contexts: &'g HashMap<String, FileContext>,
        model: Option<&'g ProjectModel>,
    ) -> Self {
        let respelled_types = index
            .defs
            .iter()
            .filter(|def| is_respelled(&def.id))
            .map(|def| plain_name(&def.name))
            .collect();
        LookupChains {
            index,
            contexts,
            model,
            respelled_types,
            chains: HashMap::new(),
            bases: RefCell::default(),
        }
    }

    pub(super) fn of(&mut self, start: usize) -> Rc<LookupChain> {
        if let Some(chain) = self.chains.get(&start) {
            return Rc::clone(chain);
        }
        let chain = Rc::new(self.build(start));
        self.chains.insert(start, Rc::clone(&chain));
        chain
    }

    /// Whether some declaration spells the type name in another way.
    pub(super) fn respells_type(&self, name: &str) -> bool {
        is_respelled(name) || self.respelled_types.contains(name)
    }

    fn build(&self, start: usize) -> LookupChain {
        let types = self.types_from(start, |idx| self.bases_of(idx));
        let respelled = types
            .iter()
            .flat_map(|&idx| self.member_names(idx))
            .filter(|name| is_respelled(name))
            .map(|name| plain_name(name).into_owned())
            .collect();
        LookupChain {
            proven: types.iter().all(|&idx| self.is_one_type(idx)),
            unread: types
                .iter()
                .any(|&idx| self.has_unread_base(idx, &self.bases_of(idx))),
            open_at: types.iter().position(|&idx| self.is_open(idx)),
            respelled,
            interface: self.index.defs[start].kind == "interface",
            types,
        }
    }

    fn member_names(&self, idx: usize) -> impl Iterator<Item = &'g String> {
        let lists = &self.index.member_lists[idx];
        self.index.defs[idx]
            .methods
            .iter()
            .chain(&lists.non_public_methods)
            .chain(&lists.properties)
            .chain(&lists.fields)
            .chain(&lists.events)
            .chain(&lists.lookup.parameters)
    }

    // `start`, then every base its member lookup reads, nearest first. A class
    // does not take the members of its interfaces; an interface does.
    fn types_from(
        &self,
        start: usize,
        bases_of: impl Fn(usize) -> Rc<[Option<usize>]>,
    ) -> Vec<usize> {
        let interfaces = self.index.defs[start].kind == "interface";
        let mut types = Vec::new();
        let mut next = vec![start];
        while let Some(idx) = next.pop() {
            if types.contains(&idx) {
                continue;
            }
            types.push(idx);
            let bases = bases_of(idx);
            let read = bases
                .iter()
                .rev()
                .flatten()
                .copied()
                .filter(|&base| interfaces || self.index.defs[base].kind != "interface");
            next.extend(read);
        }
        types
    }

    // Whether the declarations the index holds under this id are parts of one
    // type with one base class. A second declaration proves that only as
    // `partial`, and in a project that is known.
    fn is_one_type(&self, idx: usize) -> bool {
        let declarations = &self.index.member_lists[idx].declarations;
        let mut units = declarations.iter().map(|(file, _)| self.unit(file));
        let parts = declarations.iter().all(|(_, partial)| *partial)
            && units
                .next()
                .is_some_and(|first| first.is_some() && units.all(|unit| unit == first));
        let classes = self.bases_of(idx);
        let classes = classes
            .iter()
            .flatten()
            .filter(|&&base| self.index.defs[base].kind != "interface");
        (declarations.len() == 1 || parts)
            && (self.index.defs[idx].kind == "interface" || classes.count() <= 1)
            && !self.respells_type(&self.index.defs[idx].name)
    }

    fn unit(&self, file: &str) -> Option<usize> {
        self.model?.certain_unit_of_file(file)
    }

    // A part the parser could not read, or the other part of a `partial` type
    // of which the index holds one, can declare anything.
    fn is_open(&self, idx: usize) -> bool {
        let lists = &self.index.member_lists[idx];
        lists.lookup.unread || matches!(lists.declarations.as_slice(), [(_, true)])
    }

    // Whether `idx` can have a base this index does not hold and whose members
    // a lookup would read. A struct's bases are interfaces, and a class has
    // one base class at most, so beside a base class in the graph every other
    // name is an interface.
    fn has_unread_base(&self, idx: usize, bases: &[Option<usize>]) -> bool {
        let kind = &self.index.defs[idx].kind;
        let has_class = bases
            .iter()
            .flatten()
            .any(|&base| self.index.defs[base].kind != "interface");
        kind != "struct" && bases.contains(&None) && (kind == "interface" || !has_class)
    }

    // The bases of a type, classes first; `None` for one that is not certain.
    fn bases_of(&self, idx: usize) -> Rc<[Option<usize>]> {
        if let Some(bases) = self.bases.borrow().get(&idx) {
            return Rc::clone(bases);
        }
        let bases = self.read_bases(idx, |r, file| {
            self.written_base(r, file)
                .filter(|&base| self.is_nearest(r, base))
        });
        self.bases.borrow_mut().insert(idx, Rc::clone(&bases));
        bases
    }

    fn read_bases(
        &self,
        idx: usize,
        read: impl Fn(&FragRef, &str) -> Option<usize>,
    ) -> Rc<[Option<usize>]> {
        let mut bases: Vec<Option<usize>> = Vec::new();
        let lists = &self.index.member_lists[idx];
        for (r, file) in &lists.base_refs {
            let base = read(r, file).filter(|_| !lists.lookup.respelled_base);
            if !bases.contains(&base) {
                bases.push(base);
            }
        }
        bases.sort_by_key(|base| base.is_none_or(|b| self.index.defs[b].kind == "interface"));
        bases.into()
    }

    // The type a base list names, by the rules of its own place in the file.
    // C# has no lookup by a unique or a trailing name, so an answer of those
    // steps can stand for a type outside the index.
    fn written_base(&self, r: &FragRef, file: &str) -> Option<usize> {
        let usings = &self.contexts.get(file)?.usings;
        let ns = r.namespace.as_deref().unwrap_or("");
        if is_respelled(ns) || usings.respells() {
            return None;
        }
        let base = match resolve_ref(r, usings, ns, self.index, self.contexts) {
            Resolution::Resolved(_, Via::Global | Via::Suffix) => None,
            Resolution::Resolved(base, _) => Some(base),
            _ => None,
        }?;
        let owned = |file: &str| self.model.is_none() || self.unit(file).is_some();
        let certain = owned(file) && owned(&self.index.defs[base].file);
        (certain && !self.respells_type(&r.name)).then_some(base)
    }

    // Whether no type nested in an enclosing type or in one of its bases takes
    // the name before `base`. C# searches those first, from the inside out.
    fn is_nearest(&self, r: &FragRef, base: usize) -> bool {
        if r.outer_types.is_empty() {
            return true;
        }
        if r.qualified.is_some() {
            return false;
        }
        let ns = r.namespace.as_deref().unwrap_or("");
        for depth in (1..=r.outer_types.len()).rev() {
            let Some(outer) = enclosing_def(self.index, ns, &r.outer_types[..depth], None) else {
                return false;
            };
            let nested = |idx: usize| {
                let id = format!("{}+{}", self.index.defs[idx].id, r.name);
                type_candidate(self.index, &id, r.type_arg_count)
            };
            if nested(outer) == Some(base) {
                return true;
            }
            let bases_of = |idx| self.read_bases(idx, |r, file| self.written_base(r, file));
            let types = self.types_from(outer, bases_of);
            let hidden = types.iter().any(|&idx| {
                nested(idx).is_some()
                    || self.is_open(idx)
                    || self.has_unread_base(idx, &bases_of(idx))
            });
            if hidden {
                return false;
            }
        }
        true
    }
}

/// The one def of an enclosing type. The reference records the innermost
/// type's own arity only, so an outer type whose id two arities share has no
/// provable def.
pub(super) fn enclosing_def(
    index: &DefIndex,
    ns: &str,
    chain: &[String],
    arity: Option<usize>,
) -> Option<usize> {
    let nested = chain.join("+");
    let id = if ns.is_empty() {
        nested
    } else {
        format!("{ns}.{nested}")
    };
    if let Some(arity) = arity {
        return index
            .qualified_name_and_arity_to_def
            .get(&(id, arity))
            .copied();
    }
    let mut same_id = index
        .simple_name_to_defs
        .get(chain.last()?)?
        .iter()
        .copied()
        .filter(|&idx| index.defs[idx].id == id);
    let only = same_id.next()?;
    same_id.next().is_none().then_some(only)
}
