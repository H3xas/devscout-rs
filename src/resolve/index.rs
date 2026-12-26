use crate::extract::{Extent, LookupFacts};
use crate::graph::{
    AlsoIn, BuildOnly, Def, FragDef, FragDelegateSignature, FragExtensionMethod, FragFact,
    FragName, FragRef, Fragment, OrderedMap,
};
use std::collections::{HashMap, HashSet};

use super::explicit_overloads::{effective_marks, refused_names, ReadableMarks};

// ---------------------------------------------------------------------------
// Def index.
// ---------------------------------------------------------------------------

/// `Vec<Def>` in first-insertion order (partial-class duplicates land in
/// `also_in`, never as a second Vec entry) plus two lookup indexes over it:
/// `qualified_name_to_def` (id -> index, every def incl. enum members) and
/// `simple_name_to_defs` (bare name -> indexes, EVERY def EXCEPT enum members
/// -- the asymmetry described in the module header).
pub struct DefIndex {
    /// The defs value.
    pub defs: Vec<Def>,
    /// Parallel to `defs` (same indexes), NOT fields on `Def`: a def's
    /// property/field lists are RESOLUTION inputs only. No graph.json reader
    /// consumes them (graph-query walks EDGES), so serializing them would
    /// multiply the def table's size on disk and in every `scout refs`/`scout
    /// impact` read for nothing. Keeping them off `Def` keeps the on-disk def
    /// rows to exactly the serialized fields.
    pub member_lists: Vec<MemberLists>,
    /// The qualified name to def value.
    pub qualified_name_to_def: HashMap<String, usize>,
    /// The qualified name and arity to def value.
    pub qualified_name_and_arity_to_def: HashMap<(String, usize), usize>,
    /// The simple name to defs value.
    pub simple_name_to_defs: HashMap<String, Vec<usize>>,
    /// The extension tier's own lookup: "<method_name> <this_type>" (one ASCII
    /// space) -> every candidate declaring that PAIR, as (def index, entry).
    ///
    /// The key was the (name, this_type, arity) TRIPLE until the range
    /// amendment. Arity moved out of the key and into a per-entry range filter
    /// because an exact arity is not the language's rule:
    /// `Send(this T t, X a, Y b = null)` accepts two OR three arguments, and
    /// keying on 3 alone made a call with two arguments miss it -- which in turn
    /// made a DIFFERENT class's exact-arity-2 `Send` look like the only
    /// candidate and win an edge it had no right to -- the false-uniqueness
    /// shape.
    ///
    /// Build order is def order -- files in fragment-map order, defs in source
    /// order, extension entries in declaration order -- so a bucket holding two
    /// candidates holds them in the same order on every run. The tier refuses on
    /// a 2-candidate bucket anyway; the order is pinned because it is what a
    /// later scored tier would read.
    pub extension_index: HashMap<String, Vec<ExtCandidate>>,
    /// Member name -> every def that vouches for a member of that name, the
    /// pool the scored tier's UNIQUENESS FALLBACK draws from when a ref's
    /// qualifier resolves to nothing at all (`x.Tally()` where the extractor
    /// could vouch for no type for `x`). Built AFTER the main def loop, not
    /// during it, so a partial class contributes its accumulated member set once
    /// instead of appearing in a bucket per declaring file.
    ///
    /// Insertion order is def order (fragment order, then source order), and
    /// within one def the names are collected methods -> properties -> fields ->
    /// extension-method names, first insertion winning. This order decides which
    /// candidates a `<= SCORED_UNIQUENESS_CAP` pool holds.
    pub member_name_to_defs: HashMap<String, Vec<usize>>,
}

/// One bucket slot: which def declares the entry, and the entry itself (the
/// range + generic-argument facts the tier filters on).
pub struct ExtCandidate {
    /// The def idx value.
    pub def_idx: usize,
    /// The entry value.
    pub entry: FragExtensionMethod,
}

/// The non-method halves of a def's member surface. `methods` stays on `Def`
/// (it IS serialized).
#[derive(Default)]
pub struct MemberLists {
    /// The properties value.
    pub properties: Vec<String>,
    /// The fields value.
    pub fields: Vec<String>,
    /// Private property and field names, unioned across partial declarations.
    pub private_members: Vec<String>,
    /// Names exposed by at least one declaration; private siblings cannot hide them.
    pub accessible_members: HashSet<String>,
    /// Kept here for the same reason as `properties`/`fields`: a resolution
    /// input, never a serialized def field. Holds the (name, this_type,
    /// arity_min, arity_max) QUADRUPLES this def has already contributed, so a
    /// partial class re-declaring one of its own entries in a second file can
    /// never push the def into its own extension bucket twice and make itself
    /// look like two candidates.
    pub extension_methods: Vec<(String, String, usize, i64)>,
    /// DIRECT base-type names, unioned across a partial class's declarations,
    /// resolved LAZILY by the veto walk.
    pub bases: Vec<String>,
    /// The declaring type's own type-parameter names (empty for a non-generic
    /// declaration). A resolution input, like `bases`: the ctor-DI resolver's
    /// "is this def itself an open-generic implementation" signal. First
    /// declaration wins, like `namespace`/`kind` -- not unioned across a partial
    /// class the way `bases` is.
    pub type_params: Vec<String>,
    /// Per base name that carried a type-argument list, that list's generic-arg
    /// descriptors relative to `type_params`. First declaration wins, same as
    /// `type_params`.
    pub base_generic_args: Vec<(String, Vec<String>)>,
    /// Method name -> declared return type NAME, the fact that turns a
    /// `var x = Q.M(...)` local into an ordinary receiver. A partial class's
    /// later parts contribute the names the first part did not answer; a name it
    /// already answered keeps its answer.
    pub method_returns: OrderedMap<String>,
    /// Property name -> declared type fact, the second half of a property hop.
    /// Merged across a partial class exactly like `method_returns`.
    pub property_types: OrderedMap<FragFact>,
    /// Field name -> declared type fact, the field half of a bare-identifier
    /// receiver's type when the file that reads it carries no local/
    /// parameter/field fact of its own for the name (a sibling partial-class
    /// file's field, reached only through this merged table). Merged across
    /// a partial class exactly like `property_types`.
    pub field_types: OrderedMap<FragFact>,
    /// The file whose declaration supplied each `property_types` /
    /// `field_types` entry -- one key per key of the table beside it, filled
    /// in at merge time. Purely an in-memory bookkeeping table (nothing here
    /// is serialized), and the only record of WHERE a merged fact came from:
    /// a partial class's def carries the FIRST declaring file, which is not
    /// necessarily the file that declared any given member. The type name a
    /// fact holds is a bare identifier that only means anything under the
    /// `using` directives, aliases and namespace of the file that WROTE it,
    /// so `bare_receiver_field_or_property_type`'s caller resolves it in
    /// that file's context rather than the reading file's.
    pub property_type_files: OrderedMap<String>,
    /// The `field_types` half of `property_type_files`.
    pub field_type_files: OrderedMap<String>,
    /// Method name -> the generic-arg descriptors `method_returns` itself
    /// strips off (see `FragDef.method_return_args`), read ONLY by the
    /// awaited-call unwrap: an entry here exists exactly when the same name
    /// has a `method_returns` entry AND that return type carried a
    /// top-level type-argument list. Merged across a partial class exactly
    /// like `method_returns`.
    pub method_return_args: OrderedMap<Vec<String>>,
    /// Declared method names `methods` (on `Def`) does not carry -- see
    /// `FragDef.non_public_methods`. Merged across a partial class exactly
    /// like `properties`/`fields` (union, first-insertion order). Read ONLY
    /// by `declares_member_any_visibility`, itself read ONLY for
    /// hierarchy-internal receivers (`base.` and the `this.` shape's own
    /// base walk); every other caller of a "does this def declare the
    /// member" question keeps reading `Def.methods` alone.
    pub non_public_methods: Vec<String>,
    /// Method name -> the (min, max) argument-count ranges the overloads
    /// sharing that name accept -- see `FragDef.method_arities`. Merged
    /// across a partial class as a UNION of ranges per NAME, the way
    /// `Def.methods` unions the names themselves: every declaring part
    /// contributes the overloads it declares, duplicates dropped, because
    /// the parts of one partial class share a single overload set and a
    /// call some part's overload accepts is a call the type accepts. Read
    /// by `declares_member`/`declares_member_any_visibility` for a ref that
    /// carries an `argCount`.
    pub method_arities: OrderedMap<Vec<(usize, i64)>>,
    /// Method name -> each overload's (min, max, type-parameter count): a
    /// `method_arities` range paired with the count at the same position of
    /// `FragDef.method_type_arities`. Merged across a partial class as a
    /// union of triples per name, so two parts' overloads sharing a range
    /// but not a count both survive. Read by `method_call_admits` for a call
    /// written with a type-argument list.
    pub overload_counts: OrderedMap<Vec<(usize, i64, usize)>>,
    /// Names some declaring part recorded ranges for but no aligned counts;
    /// `method_call_admits` keeps the value-only rule for them.
    pub unpaired_overload_names: Vec<String>,
    /// Method name -> the overloads' own parameter-descriptor lists, each
    /// paired with the file whose fragment declared it -- see
    /// `FragDef.method_params`. Merged across a partial class as a UNION per
    /// NAME, the way `method_arities` is: every declaring part contributes
    /// the overloads it declares, an overload whose `params` list already
    /// exists for that name skipped (first file wins for duplicates). In
    /// memory only; nothing here is serialized.
    pub method_params: HashMap<String, Vec<MethodOverloadParams>>,
    /// Names whose explicit-overload mark the catch-all rule refused. Every
    /// overload of such a name is unmarked, so each reader keeps the base
    /// behavior, and the overload abstention answers `false` rather than
    /// ranking a set it cannot trust. Merged across a partial class as a
    /// union, first-insertion order.
    pub unknown_explicit_names: Vec<String>,
    /// Declared method names carrying the literal `override` modifier -- see
    /// `FragDef.override_methods`. Merged across a partial class exactly like
    /// `non_public_methods`: union, first-insertion order. Read ONLY by the
    /// resolver's member-level `overrides` pass, itself run only for a type
    /// already known to be a registered DI implementation.
    pub override_methods: Vec<String>,
    /// Declared event names, unioned across a partial type's declarations.
    pub events: Vec<String>,
    /// The names of `FragDef.lookup`, unioned the same way; `unread` when any
    /// declaration is, or when a base name has no `inherits` reference.
    pub lookup: LookupFacts,
    /// Each declaration's file and whether it is written `partial`.
    pub declarations: Vec<(String, bool)>,
    /// The `inherits` references of every declaration, each with its file: a
    /// base name only means what its own place in that file says.
    pub base_refs: Vec<(FragRef, String)>,
    /// A `delegate` def's return and type-parameter occurrences (see
    /// `FragDef.delegate_signature`), from its one declaration.
    pub delegate_signature: Option<FragDelegateSignature>,
}

/// One method overload's parameter-descriptor list plus its declaring file.
///
/// The (params, file) pair `MemberLists::method_params` keeps per method
/// name. In-memory resolution input only; nothing here is serialized.
pub struct MethodOverloadParams {
    /// The parameter type descriptors, in order (see extract.rs's
    /// `type_descriptor`/`DefRecord::method_params`).
    pub params: Vec<String>,
    /// The fragment-relative file path that declared this overload.
    pub file: String,
    /// The overload's own type parameters, when its fragment recorded both
    /// their count and their sites aligned with `params`.
    pub type_params: Option<OwnTypeParams>,
    /// The range from the same declaration and position as `params`.
    pub arity: Option<(usize, i64)>,
    /// Whether this overload is an explicit interface implementation. Member
    /// lookup on the declaring type never finds one, so the readers that rank
    /// or count overloads leave it out of the view they read.
    pub explicit: bool,
}

/// One overload's own type parameters: its count from
/// `FragDef.method_type_arities`, and per parameter the `(k, position)` sites
/// from `FragDef.method_type_param_sites`, every `k` below `count`.
#[derive(Clone, PartialEq, Eq)]
pub struct OwnTypeParams {
    /// The overload's own type-parameter count.
    pub count: usize,
    /// Per parameter, where each own type parameter occurs.
    pub sites: Vec<Vec<(usize, i64)>>,
}

// One declaring part's overloads for every method name, each paired with its
// own type-parameter facts at the same position. A name whose counts or sites
// are missing, or of another length than its descriptors, pairs nothing, so a
// fact the extractor did not record never narrows a binding.
fn overloads_of(
    d: &FragDef,
    file: &str,
    marks: &ReadableMarks,
) -> Vec<(String, Vec<MethodOverloadParams>)> {
    d.method_params
        .iter()
        .map(|(name, overloads)| {
            let counts = d
                .method_type_arities
                .get(name)
                .filter(|c| c.len() == overloads.len());
            let sites = d
                .method_type_param_sites
                .get(name)
                .filter(|s| s.len() == overloads.len());
            let ranges = d
                .method_arities
                .get(name)
                .filter(|r| r.len() == overloads.len());
            let explicit = marks.positions.get(name);
            let entries = overloads
                .iter()
                .enumerate()
                .map(|(k, params)| MethodOverloadParams {
                    params: params.clone(),
                    file: file.to_string(),
                    arity: ranges.map(|r| r[k]),
                    explicit: explicit.is_some_and(|at| at.contains(&k)),
                    type_params: counts.zip(sites).and_then(|(counts, sites)| {
                        let (count, sites) = (counts[k], &sites[k]);
                        (sites.len() == params.len()
                            && sites.iter().flatten().all(|&(tp, _)| tp < count))
                        .then(|| OwnTypeParams {
                            count,
                            sites: sites.clone(),
                        })
                    }),
                })
                .collect();
            (name.clone(), entries)
        })
        .collect()
}

#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "one ordered pass building every lookup table the resolver ladder reads, so the tables stay mutually consistent"
)]
pub(super) fn build_def_index(fragments_by_file: &[(String, Fragment)]) -> DefIndex {
    let mut defs: Vec<Def> = Vec::new();
    let mut member_lists: Vec<MemberLists> = Vec::new();
    let mut qualified_name_to_def: HashMap<String, usize> = HashMap::new();
    let mut qualified_name_and_arity_to_def: HashMap<(String, usize), usize> = HashMap::new();
    let mut simple_name_to_defs: HashMap<String, Vec<usize>> = HashMap::new();
    let mut extension_index: HashMap<String, Vec<ExtCandidate>> = HashMap::new();

    // One entry per key of `map`, all naming `file` -- the shape
    // `MemberLists::property_type_files`/`field_type_files` hold for a def's
    // FIRST declaration, where every fact came from the same file by
    // construction.
    fn keys_mapped_to_file<V>(map: &OrderedMap<V>, file: &str) -> OrderedMap<String> {
        let mut out = OrderedMap::new();
        for (name, _) in map.iter() {
            out.insert(name.clone(), file.to_string());
        }
        out
    }

    // Dedupe on the def's OWN quadruple list FIRST, then push into the bucket --
    // the guard is what keeps one def out of the same bucket twice.
    fn add_extension_method(
        member_lists: &mut [MemberLists],
        extension_index: &mut HashMap<String, Vec<ExtCandidate>>,
        idx: usize,
        entry: &FragExtensionMethod,
    ) {
        let listed = member_lists[idx]
            .extension_methods
            .iter()
            .any(|(n, t, lo, hi)| {
                *n == entry.name
                    && *t == entry.this_type
                    && *lo == entry.arity_min
                    && *hi == entry.arity_max
            });
        let bucket = extension_index
            .entry(format!("{} {}", entry.name, entry.this_type))
            .or_default();
        // Overloads sharing a value range but not a type-parameter count
        // stay separate candidates, so a written type-argument list can pick
        // the one it names.
        if listed
            && bucket.iter().any(|c| {
                c.def_idx == idx
                    && c.entry.arity_min == entry.arity_min
                    && c.entry.arity_max == entry.arity_max
                    && c.entry.type_param_count == entry.type_param_count
            })
        {
            return;
        }
        if !listed {
            member_lists[idx].extension_methods.push((
                entry.name.clone(),
                entry.this_type.clone(),
                entry.arity_min,
                entry.arity_max,
            ));
        }
        bucket.push(ExtCandidate {
            def_idx: idx,
            entry: entry.clone(),
        });
    }

    // Duplicate selection can discard a declaring file, so refusal must be
    // complete before any marked overload enters the merge.
    let refused = refused_names(fragments_by_file);
    for (file, frag) in fragments_by_file {
        for d in &frag.defs {
            let def_key = (d.id.clone(), d.type_params.len());
            let marks = effective_marks(d, &refused[&def_key]);
            let accessible_members = d
                .fields
                .iter()
                .chain(&d.properties)
                .filter(|name| !d.private_members.contains(name))
                .cloned();
            match qualified_name_and_arity_to_def.get(&def_key) {
                None => {
                    let idx = defs.len();
                    defs.push(Def {
                        id: d.id.clone(),
                        name: d.name.clone(),
                        namespace: d.namespace.clone(),
                        kind: d.kind.clone(),
                        file: file.clone(),
                        line: d.line,
                        methods: d.methods.clone(),
                        test_methods: d.test_methods.clone(),
                        also_in: Vec::new(),
                        end_line: d.end_line,
                        local: false,
                        extent: BuildOnly(Extent::from_points(d.start_at, d.end_at)),
                    });
                    member_lists.push(MemberLists {
                        properties: d.properties.clone(),
                        fields: d.fields.clone(),
                        private_members: d.private_members.clone(),
                        accessible_members: accessible_members.collect(),
                        extension_methods: Vec::new(),
                        bases: d.bases.clone(),
                        type_params: d.type_params.clone(),
                        base_generic_args: d
                            .base_generic_args
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        method_returns: d.method_returns.clone(),
                        property_types: d.property_types.clone(),
                        field_types: d.field_types.clone(),
                        property_type_files: keys_mapped_to_file(&d.property_types, file),
                        field_type_files: keys_mapped_to_file(&d.field_types, file),
                        method_return_args: d.method_return_args.clone(),
                        non_public_methods: d.non_public_methods.clone(),
                        method_arities: d.method_arities.clone(),
                        overload_counts: OrderedMap::new(),
                        unpaired_overload_names: Vec::new(),
                        method_params: overloads_of(d, file, &marks).into_iter().collect(),
                        unknown_explicit_names: marks.unknown.clone(),
                        override_methods: d.override_methods.clone(),
                        events: Vec::new(),
                        lookup: LookupFacts::default(),
                        declarations: Vec::new(),
                        base_refs: Vec::new(),
                        delegate_signature: d.delegate_signature.clone(),
                    });
                    pair_overload_counts(&mut member_lists[idx], d);
                    for e in &d.extension_methods {
                        add_extension_method(&mut member_lists, &mut extension_index, idx, e);
                    }
                    qualified_name_to_def.entry(d.id.clone()).or_insert(idx);
                    qualified_name_and_arity_to_def.insert(def_key, idx);
                    // Enum members are reachable by exact id (below, via
                    // qualified_name_to_def) but deliberately excluded from
                    // simple_name_to_defs -- see module header.
                    if d.kind != "enum-member" {
                        simple_name_to_defs
                            .entry(d.name.clone())
                            .or_default()
                            .push(idx);
                    }
                }
                Some(&idx) => {
                    member_lists[idx]
                        .accessible_members
                        .extend(accessible_members);
                    // A partial class contributes its own members to the same
                    // record; first declaring file wins the order, later ones
                    // append what is new.
                    defs[idx].also_in.push(AlsoIn {
                        file: file.clone(),
                        line: d.line,
                    });
                    for m in &d.methods {
                        if !defs[idx].methods.contains(m) {
                            defs[idx].methods.push(m.clone());
                        }
                    }
                    // Test-coverage stage -- unioned exactly like `methods`
                    // above it, so a partial test class split across two files
                    // is one def declaring the union of both parts' tests.
                    for t in &d.test_methods {
                        if !defs[idx].test_methods.contains(t) {
                            defs[idx].test_methods.push(t.clone());
                        }
                    }
                    for p in &d.properties {
                        if !member_lists[idx].properties.contains(p) {
                            member_lists[idx].properties.push(p.clone());
                        }
                    }
                    for name in &d.private_members {
                        if !member_lists[idx].private_members.contains(name) {
                            member_lists[idx].private_members.push(name.clone());
                        }
                    }
                    for f in &d.fields {
                        if !member_lists[idx].fields.contains(f) {
                            member_lists[idx].fields.push(f.clone());
                        }
                    }
                    for m in &d.non_public_methods {
                        if !member_lists[idx].non_public_methods.contains(m) {
                            member_lists[idx].non_public_methods.push(m.clone());
                        }
                    }
                    for m in &d.override_methods {
                        if !member_lists[idx].override_methods.contains(m) {
                            member_lists[idx].override_methods.push(m.clone());
                        }
                    }
                    for e in &d.extension_methods {
                        add_extension_method(&mut member_lists, &mut extension_index, idx, e);
                    }
                    for b in &d.bases {
                        if !member_lists[idx].bases.contains(b) {
                            member_lists[idx].bases.push(b.clone());
                        }
                    }
                    // A partial class's later parts contribute the member types
                    // the first part did not declare; a name the first part
                    // already answered keeps its answer, the same
                    // first-declaration-wins rule the extractor applies within
                    // one declaration.
                    for (name, returns) in d.method_returns.iter() {
                        if member_lists[idx].method_returns.get(name).is_none() {
                            member_lists[idx]
                                .method_returns
                                .insert(name.clone(), returns.clone());
                        }
                    }
                    // The declaring FILE is recorded alongside each fact
                    // it accepts -- see `MemberLists::property_type_files`:
                    // a type name is only meaningful under the usings of
                    // the file that wrote it, and for a partial class that
                    // is not always the def's own first-declaring file.
                    for (name, fact) in d.property_types.iter() {
                        if member_lists[idx].property_types.get(name).is_none() {
                            member_lists[idx]
                                .property_types
                                .insert(name.clone(), fact.clone());
                            member_lists[idx]
                                .property_type_files
                                .insert(name.clone(), file.clone());
                        }
                    }
                    for (name, fact) in d.field_types.iter() {
                        if member_lists[idx].field_types.get(name).is_none() {
                            member_lists[idx]
                                .field_types
                                .insert(name.clone(), fact.clone());
                            member_lists[idx]
                                .field_type_files
                                .insert(name.clone(), file.clone());
                        }
                    }
                    for (name, args) in d.method_return_args.iter() {
                        if member_lists[idx].method_return_args.get(name).is_none() {
                            member_lists[idx]
                                .method_return_args
                                .insert(name.clone(), args.clone());
                        }
                    }
                    // A UNION per NAME, unlike `method_returns` above: a
                    // partial class's parts declare OVERLOADS of one name,
                    // not competing answers for it, so `void Run()` in one
                    // file and `void Run(int)` in another must both be
                    // admitted -- first-declaration-wins here would have
                    // hidden the sibling file's overload and made
                    // `method_arity_admits` refuse a call the type really
                    // accepts. Ranges already recorded are not repeated, so
                    // a part re-declaring an overload the merged set holds
                    // leaves the set unchanged.
                    for (name, ranges) in d.method_arities.iter() {
                        let mut merged = member_lists[idx]
                            .method_arities
                            .get(name)
                            .cloned()
                            .unwrap_or_default();
                        for range in ranges {
                            if !merged.contains(range) {
                                merged.push(*range);
                            }
                        }
                        member_lists[idx]
                            .method_arities
                            .insert(name.clone(), merged);
                    }
                    pair_overload_counts(&mut member_lists[idx], d);
                    // A UNION per NAME, same as `method_arities` just above:
                    // every declaring part's overloads are admitted. The one
                    // duplicate rule that looks at the mark is the partial
                    // shape C# itself merges: the parts declare one name with
                    // one lookup overload and one explicit implementation
                    // whose parameter list matches, and lookup keeps the
                    // lookup overload in either file order. So an incoming
                    // unmarked duplicate replaces a marked one whole, while
                    // two unmarked duplicates keep the first file and two
                    // marked duplicates keep one marked entry.
                    for (name, overloads) in overloads_of(d, file, &marks) {
                        let merged = member_lists[idx].method_params.entry(name).or_default();
                        for overload in overloads {
                            match merged.iter_mut().find(|o| {
                                o.params.len() == overload.params.len()
                                    && o.params
                                        .iter()
                                        .zip(&overload.params)
                                        .all(|(a, b)| super::descriptor_input::equivalent(a, b))
                                    && o.type_params == overload.type_params
                            }) {
                                Some(existing) if existing.explicit && !overload.explicit => {
                                    *existing = overload;
                                }
                                Some(_) => {}
                                None => merged.push(overload),
                            }
                        }
                    }
                }
            }
        }
    }

    for (file, frag) in fragments_by_file {
        let inherits: Vec<&FragRef> = frag.refs.iter().filter(|r| r.kind == "inherits").collect();
        for d in frag.defs.iter().filter(|d| d.kind != "enum-member") {
            let idx = qualified_name_and_arity_to_def[&(d.id.clone(), d.type_params.len())];
            add_declaration_facts(&mut member_lists[idx], file, d, &frag.names, &inherits);
        }
    }

    // See `DefIndex::member_name_to_defs`. A second pass over the ALREADY-MERGED
    // def records, so a partial class spread over three files lands in each of
    // its member-name buckets exactly once.
    let mut member_name_to_defs: HashMap<String, Vec<usize>> = HashMap::new();
    for idx in 0..defs.len() {
        let mut names: Vec<&str> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for m in &defs[idx].methods {
            if seen.insert(m.as_str()) {
                names.push(m.as_str());
            }
        }
        for p in &member_lists[idx].properties {
            if seen.insert(p.as_str()) {
                names.push(p.as_str());
            }
        }
        for f in &member_lists[idx].fields {
            if seen.insert(f.as_str()) {
                names.push(f.as_str());
            }
        }
        for (name, ..) in &member_lists[idx].extension_methods {
            if seen.insert(name.as_str()) {
                names.push(name.as_str());
            }
        }
        for n in names {
            member_name_to_defs
                .entry(n.to_string())
                .or_default()
                .push(idx);
        }
    }

    DefIndex {
        defs,
        member_lists,
        qualified_name_to_def,
        qualified_name_and_arity_to_def,
        simple_name_to_defs,
        extension_index,
        member_name_to_defs,
    }
}

// What only the lookup of a name without a receiver reads, from one
// declaration of the type in `file`.
fn add_declaration_facts(
    lists: &mut MemberLists,
    file: &str,
    d: &FragDef,
    names: &[FragName],
    inherits: &[&FragRef],
) {
    fn add<'n>(to: &mut Vec<String>, names: impl IntoIterator<Item = &'n String>) {
        for name in names {
            if !to.contains(name) {
                to.push(name.clone());
            }
        }
    }
    let events = names
        .iter()
        .filter(|name| name.kind == "event" && name.owner == d.id);
    add(&mut lists.events, events.map(|name| &name.name));
    let lookup = &mut lists.lookup;
    add(&mut lookup.by_ref_methods, &d.lookup.by_ref_methods);
    add(&mut lookup.not_inherited, &d.lookup.not_inherited);
    add(&mut lookup.parameters, &d.lookup.parameters);
    add(&mut lookup.misplaced, &d.lookup.misplaced);
    lists
        .declarations
        .push((file.to_string(), d.lookup.partial));

    let own: Vec<&FragRef> = inherits
        .iter()
        .copied()
        .filter(|r| declares_base(d, r))
        .collect();
    lookup.respelled_base |= d.lookup.respelled_base;
    lookup.unread |= d.lookup.unread || !d.bases.iter().all(|b| own.iter().any(|r| r.name == *b));
    let own = own.into_iter().map(|r| (r.clone(), file.to_string()));
    lists.base_refs.extend(own);
}

// Whether the `inherits` reference stands in the base list of `d`: inside the
// declaration, and under the types that enclose it rather than under itself.
fn declares_base(d: &FragDef, r: &FragRef) -> bool {
    let (Some(start), Some(end), Some(at)) = (d.start_at, d.end_at, r.at) else {
        return false;
    };
    if at < start || at >= end {
        return false;
    }
    let scope = r.outer_types.join("+");
    let ns = r.namespace.as_deref().unwrap_or("");
    let path = [ns, scope.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".");
    let joint = if scope.is_empty() { "." } else { "+" };
    let id = d.id.strip_suffix(d.name.as_str());
    id.is_some_and(|id| id.strip_suffix(joint).unwrap_or(id) == path)
}

// Adds one declaring part's overloads to `overload_counts`, each range paired
// with the type-parameter count recorded at its own position. A name whose
// counts are missing or of another length than its ranges cannot be paired
// position for position, so it is marked unpaired rather than guessed.
fn pair_overload_counts(lists: &mut MemberLists, d: &FragDef) {
    for (name, ranges) in d.method_arities.iter() {
        let Some(counts) = d
            .method_type_arities
            .get(name)
            .filter(|counts| counts.len() == ranges.len())
        else {
            if !lists.unpaired_overload_names.contains(name) {
                lists.unpaired_overload_names.push(name.clone());
            }
            continue;
        };
        let mut merged = lists.overload_counts.get(name).cloned().unwrap_or_default();
        for (&(min, max), &count) in ranges.iter().zip(counts) {
            if !merged.contains(&(min, max, count)) {
                merged.push((min, max, count));
            }
        }
        lists.overload_counts.insert(name.clone(), merged);
    }
}

// A synthetic bare type reference, for re-running the ladder on a name the
// RESOLVER derived rather than one it read off a ref: a base type, a receiver's
// recorded type, a property's declared type, a callee's owner. Every field
// except `name`/`outer_types` is what a bare, non-generic, non-member reference
// carries, so a probe can never re-enter a member tier by accident.
pub(super) fn name_probe(name: String, namespace: &str, outer_types: Vec<String>) -> FragRef {
    FragRef {
        kind: "uses-type".to_string(),
        name,
        qualified: None,
        member: None,
        line: 0,
        namespace: Some(namespace.to_string()),
        type_arg_count: None,
        generic: false,
        receiver_type: None,
        arg_count: None,
        receiver_args: None,
        outer_types,
        args: None,
        receiver_property_owner: None,
        receiver_call_owner: None,
        receiver_call_member: None,
        receiver_base: false,
        receiver_awaited: false,
        receiver_local: false,
        receiver_lambda: None,
        receiver_nullable: false,
        lambda_arg_arity: None,
        method_type_arg_count: None,
        lambda_arg_shape: None,
        receiver_type_qualified: None,
        arg_types: None,
        type_parameter: None,
        unqualified_call: false,
        unqualified_read: false,
        read_as_qualifier: false,
        at: None,
    }
}
