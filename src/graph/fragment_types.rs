use serde::{Deserialize, Serialize};

use crate::extract::{self, LookupFacts, Point};

pub use super::argument_types::FragArgType;
use super::call_shape_types::{FragDelegateSignature, FragLambdaShape, FragOverloadSites};
use super::explicit_overloads::ExplicitMark;
pub use super::messaging_types::{
    FragEnclosingCall, FragHandlerRegistration, FragPublish, FragRegistration,
};
use super::ordered::OrderedMap;

// ---------------------------------------------------------------------------
// Fragments cache schema -- the RAW (unresolved) per-file extraction output,
// keyed by repo-relative path. Mirrors extract.rs's DefRecord/UsingRecord/
// RefRecord field-for-field; the serde impls live here rather than on the
// extractor's own types.
// ---------------------------------------------------------------------------

/// Field order is significant: id, name, namespace, kind, line, methods, then
/// the member-fact additions in that exact order -- properties, fields,
/// methodReturns -- and after those extensionMethods, appended LAST. Each is
/// omitted entirely when empty, so a type declaring none of them serializes
/// exactly as it did before those additions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragDef {
    /// The id value.
    pub id: String,
    /// The name value.
    pub name: String,
    /// The namespace value.
    pub namespace: String,
    /// The kind value.
    pub kind: String,
    /// The line value.
    pub line: usize,
    /// The methods value.
    pub methods: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// The properties value.
    pub properties: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    /// The fields value.
    pub fields: Vec<String>,
    /// Private property and field names; absent in fragments from an older generation.
    #[serde(
        default,
        rename = "privateMembers",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub private_members: Vec<String>,
    /// Member name -> declared return type NAME, in FIRST-DECLARATION SOURCE
    /// ORDER -- deliberately `OrderedMap`, never a `BTreeMap`: this is an
    /// ordered pair list, and sorting the keys here would break the
    /// serialized bytes.
    #[serde(
        default,
        rename = "methodReturns",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_returns: OrderedMap<String>,
    /// The extension methods this type declares, in source
    /// order, deduped by (name, thisType, arityMin, arityMax). Appended after
    /// `method_returns`, and omitted entirely when empty, so a type declaring
    /// none keeps its exact prior bytes.
    #[serde(
        default,
        rename = "extensionMethods",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub extension_methods: Vec<FragExtensionMethod>,
    /// DIRECT base-type identifiers, source
    /// order, deduped. Appended LAST, after `extension_methods`, omitted when
    /// empty. A resolution input only: `resolve_graph` strips it (along with
    /// properties/fields/extensionMethods) before graph.json's def rows, so
    /// the on-disk def bytes are unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<String>,
    /// The declaring type's own type-parameter names, empty for
    /// every non-generic declaration. Appended after `bases`, omitted when
    /// empty. A resolution input, like `bases`: the ctor-DI resolver's
    /// "is this def itself an open-generic implementation" signal.
    #[serde(default, rename = "typeParams", skip_serializing_if = "Vec::is_empty")]
    pub type_params: Vec<String>,
    /// Per base name that carried a type-argument list, that
    /// list's generic-arg descriptors relative to `type_params` (`OrderedMap`
    /// for the same reason `method_returns` is one: the serialized key order
    /// is significant). Appended after `type_params`, omitted when
    /// empty.
    #[serde(
        default,
        rename = "baseGenericArgs",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub base_generic_args: OrderedMap<Vec<String>>,
    /// The methods a test framework would DISCOVER as
    /// tests, source order, deduped. Appended LAST, after `baseGenericArgs`,
    /// omitted when empty. Unlike its neighbours this one is NOT stripped by
    /// `resolve_graph`: it is what `devscout tests` answers from.
    #[serde(default, rename = "testMethods", skip_serializing_if = "Vec::is_empty")]
    pub test_methods: Vec<String>,
    /// Property name -> declared type fact, in source order and
    /// under the same dedup as `properties`. An `OrderedMap` for the same
    /// reason `method_returns` is one: the serialized key order is significant.
    /// Appended LAST, after `test_methods`, omitted when empty. A
    /// resolution input only, like `properties`/`fields`.
    #[serde(
        default,
        rename = "propertyTypes",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub property_types: OrderedMap<FragFact>,
    /// Field name -> declared type fact, in source order and
    /// under the same dedup as `fields`. Mirrors `propertyTypes` field for
    /// field: an `OrderedMap` for the same reason (the serialized key order
    /// is significant), a resolution input only, like `properties`/`fields`,
    /// and this is a purely additive field -- an absent key reads back as
    /// "no fields typed", the safe default for every fragment cached before
    /// this field existed, so it joins the schema with no cache-version
    /// bump. Appended right after `propertyTypes`, omitted when empty.
    #[serde(
        default,
        rename = "fieldTypes",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub field_types: OrderedMap<FragFact>,
    /// Per method name `methodReturns` also carries an entry for,
    /// that return type's top-level generic-arg descriptors -- the same
    /// capture `baseGenericArgs` keeps beside `bases` (see extract.rs's
    /// `DefRecord`). `methodReturns` itself is left exactly as it always
    /// was (the bare return-type identifier, "Task" for
    /// `Task<Order> GetAsync()`) so an UNAWAITED use of the same callee
    /// keeps reading "Task" unchanged; this is a purely additive sibling
    /// field, not a reshaping of `methodReturns`, which is what lets it
    /// join the schema with no cache-version bump -- an absent key reads
    /// back as "no generic args", the safe default for every fragment
    /// cached before this field existed. Appended LAST of all, after
    /// `fieldTypes`, omitted when empty.
    #[serde(
        default,
        rename = "methodReturnArgs",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_return_args: OrderedMap<Vec<String>>,
    /// Declared method names `methods` does not carry because
    /// `is_recorded_method` gates that list on a literal `public` modifier
    /// (or `kind == "interface"`, where this list is always empty). Source
    /// order, no dedup, same as `methods`. A resolution input only, like
    /// `properties`/`fields`/`bases`: `resolve_graph` strips it before
    /// graph.json's def rows. Consulted only for hierarchy-internal
    /// receivers (`base.` and the `this.` shape's own base walk); the
    /// scored tier keeps reading `methods` alone. Appended LAST of all,
    /// after `methodReturnArgs`, omitted when empty -- purely additive, so
    /// an absent key reads back as "no non-public methods", the safe
    /// default for every fragment cached before this field existed, which
    /// is what lets it join the schema with no cache-version bump.
    #[serde(
        default,
        rename = "nonPublicMethods",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub non_public_methods: Vec<String>,
    /// Method name -> the (min, max) argument-count range every overload
    /// sharing that name accepts, one tuple per overload, in declaration
    /// order -- covers every method, public and non-public alike (see
    /// `extract::DefRecord::method_arities`). `max` is -1 for an unbounded
    /// `params` overload, the same sentinel `FragExtensionMethod::arity_max`
    /// already uses. An `OrderedMap` for the same reason `methodReturns` is
    /// one: the serialized key order is significant. Appended LAST of all,
    /// after `nonPublicMethods`, omitted when empty -- purely additive, so
    /// an absent key reads back as "no arity facts", the safe default for
    /// every fragment cached before this field existed, which is what lets
    /// it join the schema with no cache-version bump.
    #[serde(
        default,
        rename = "methodArities",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_arities: OrderedMap<Vec<(usize, i64)>>,
    /// Method name -> each overload's own type-parameter count, aligned
    /// position for position with that name's `methodArities` entry (see
    /// `extract::DefRecord::method_type_arities`), omitted when empty.
    /// Joined the schema with the v26 cache bump. A name with no entry, or
    /// one whose length disagrees with `methodArities`, leaves a call
    /// written with a type-argument list on the value-only rule.
    #[serde(
        default,
        rename = "methodTypeArities",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_type_arities: OrderedMap<Vec<usize>>,
    /// Method name -> per overload, per parameter, the `[k, position]` sites
    /// of the method's own type parameters (see
    /// `extract::DefRecord::method_type_param_sites`), aligned with
    /// `methodParams` and `methodTypeArities`, omitted when empty. Joined
    /// the schema with the v27 cache bump.
    #[serde(
        default,
        rename = "methodTypeParamSites",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_type_param_sites: OrderedMap<Vec<FragOverloadSites>>,
    /// Method name -> per-overload parameter type descriptors, one
    /// `Vec<String>` per overload in declaration order -- covers every
    /// method, public and non-public alike, same method set as
    /// `methodArities` (see `extract::DefRecord::method_params`). A
    /// position naming a type parameter of the enclosing method or class is
    /// recorded as `"*"`; a parameter carrying the `this` modifier is
    /// written `"this <descriptor>"`. A `delegate` def carries exactly one
    /// entry here, keyed `"Invoke"`. An `OrderedMap` for the same reason
    /// `methodArities` is one: the serialized key order is significant.
    /// Appended LAST of all, after `methodArities`, omitted when empty.
    /// Joined the schema with the v18 cache bump: a v17 fragment read back
    /// carries none, and every overload-shape/`this`-marker/callee-slot
    /// lookup this field backs would silently see no candidates.
    #[serde(
        default,
        rename = "methodParams",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub method_params: OrderedMap<Vec<Vec<String>>>,
    /// Declared method names carrying the literal `override` modifier,
    /// source order, deduped. Appended LAST of all, after `method_params`,
    /// omitted when empty -- purely additive, so an absent key reads back
    /// as "no overrides", the safe default for every fragment cached before
    /// this field existed, which is what lets it join the schema with the
    /// same v19 cache bump `registrations` does rather than a bump of its
    /// own. Read by the resolver's member-level `overrides` pass to find
    /// the nearest in-graph base member of the same name and arity.
    #[serde(
        default,
        rename = "overrideMethods",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub override_methods: Vec<String>,
    /// Per base name that carries a NESTED generic type argument, that
    /// argument's own recursive descriptor -- see
    /// `extract::DefRecord::base_type_args`. Appended LAST of all, after
    /// `overrideMethods`, omitted when empty. Joined the schema with the
    /// v20 cache bump: a v19 fragment read back carries none, so the inner
    /// type argument of a nested base (`IConsumer<Batch<T>>`'s `T`) would
    /// be unrecoverable from the flattened `baseGenericArgs` alone.
    #[serde(
        default,
        rename = "baseTypeArgs",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub base_type_args: OrderedMap<Vec<String>>,
    /// Every distinct single type argument this type's own properties wrap
    /// -- see `extract::DefRecord::property_message_args`. Appended LAST of
    /// all, after `baseTypeArgs`, omitted when empty. Joined the schema
    /// with the v21 cache bump: a v20 fragment read back carries none, so a
    /// handler binding its messages on properties rather than on its base
    /// list would look like it handled nothing.
    #[serde(
        default,
        rename = "propertyMessageArgs",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub property_message_args: Vec<String>,
    /// Base names (a subset of `bases`) whose message-position argument at
    /// `baseGenericArgs`' own position 0 is an array type
    /// (`IConsumer<M[]>`) -- see `extract::DefRecord::array_message_bases`.
    /// Appended LAST of all, after `propertyMessageArgs`, omitted when
    /// empty. Joined the schema with the v23 cache bump: a v22 fragment
    /// read back carries none, so a single message and an array of it would
    /// read as the same base-list argument and a publish of one would
    /// silently reach a consumer of the other.
    #[serde(
        default,
        rename = "arrayMessageBases",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub array_message_bases: Vec<String>,
    /// A `delegate` def's return and type-parameter occurrences, omitted on
    /// every other def. Joined the schema with the v27 cache bump.
    #[serde(
        default,
        rename = "delegateSignature",
        skip_serializing_if = "Option::is_none"
    )]
    pub delegate_signature: Option<FragDelegateSignature>,
    #[serde(default, rename = "endLine", skip_serializing_if = "is_zero")]
    /// The end line value.
    pub end_line: usize,
    /// The parser points that bound the declaration, from the v52 cache on.
    #[serde(default, rename = "startAt", skip_serializing_if = "Option::is_none")]
    pub start_at: Option<Point>,
    /// See `start_at`.
    #[serde(default, rename = "endAt", skip_serializing_if = "Option::is_none")]
    pub end_at: Option<Point>,
    /// Method name -> the ascending `methodParams` positions that are explicit
    /// interface implementations -- see `extract::DefRecord::explicit_overloads`.
    /// Appended LAST, after `endAt`, and omitted when empty, so a def that
    /// declares no explicit implementation keeps its exact bytes. Joined the
    /// schema with the v57 cache bump: a cached v55 fragment read back carries
    /// none, so a class receiver would keep counting an explicit
    /// implementation as a reachable overload.
    #[serde(
        default,
        rename = "explicitOverloads",
        skip_serializing_if = "OrderedMap::is_empty"
    )]
    pub explicit_overloads: OrderedMap<ExplicitMark>,
    /// See `extract::LookupFacts`. Appended LAST, after `explicitOverloads`,
    /// and omitted when it has no fact.
    #[serde(
        default,
        rename = "lookupFacts",
        skip_serializing_if = "LookupFacts::is_empty"
    )]
    pub lookup: LookupFacts,
}

/// One declared type fact: the type NAME, plus its top-level
/// type-argument descriptors when the declaration carried any.
///
/// Field order (`type`, `args`, `qualifiedType`) is significant, `args` and
/// `qualifiedType` are omitted when absent, and `type` still carries the
/// bare last segment so consumers that need only a name are unaffected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragFact {
    #[serde(rename = "type")]
    /// The type name value.
    pub type_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The args value.
    pub args: Option<Vec<String>>,
    /// The written qualified path of the same declaration, set only when it
    /// wrote one. Appended LAST of all, after `args`, and omitted when
    /// absent. Joined the schema with the v28 cache bump, together with
    /// `FragRef.receiverTypeQualified`: without it a declared field or
    /// property names only the tail, and a receiver typed from that
    /// declaration resolves like a bare one.
    #[serde(
        default,
        rename = "qualifiedType",
        skip_serializing_if = "Option::is_none"
    )]
    pub qualified_type: Option<String>,
}

/// One `extensionMethods` entry. Serialized field order (`name`, `thisType`,
/// `arityMin`, `arityMax`, `thisArgs`) is significant, and serde emits struct
/// fields in declaration order. The two arity halves are NOT optional: they joined the
/// schema with the v6 cache rename, so no fragment this reader can meet is
/// missing them. `arity_max` is signed because -1 is the unbounded-`params`
/// sentinel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragExtensionMethod {
    /// The name value.
    pub name: String,
    #[serde(rename = "thisType")]
    /// The this type value.
    pub this_type: String,
    #[serde(rename = "arityMin")]
    /// The arity min value.
    pub arity_min: usize,
    #[serde(rename = "arityMax")]
    /// The arity max value.
    pub arity_max: i64,
    /// Present only when the this-parameter type is generic (the key is omitted
    /// key otherwise), so a non-generic entry keeps four fields exactly.
    #[serde(default, rename = "thisArgs", skip_serializing_if = "Option::is_none")]
    pub this_args: Option<Vec<String>>,
    /// The method's own type-parameter count, appended after `thisArgs`.
    /// Joined the schema with the v26 cache bump; an absent key reads back
    /// as unknown, which filters nothing.
    #[serde(
        default,
        rename = "typeParamCount",
        skip_serializing_if = "Option::is_none"
    )]
    pub type_param_count: Option<usize>,
}

/// One untyped lambda parameter's callee slot (see extract.rs's `LambdaSlot`).
///
/// Field order (`owner`, `member`, `argCount`, `argIndex`,
/// `arity`, `index`) is significant: serde emits struct fields in
/// declaration order under `#[serde(rename_all = "camelCase")]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FragLambdaSlot {
    /// The callee's type-name text.
    pub owner: String,
    /// The callee method name.
    pub member: String,
    /// The argument count of the callee invocation.
    pub arg_count: usize,
    /// The position of the lambda among the callee invocation's arguments.
    pub arg_index: usize,
    /// The lambda's own parameter count.
    pub arity: usize,
    /// This parameter's position inside the lambda's parameter list.
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
/// Represents `FragUsing`.
pub enum FragUsing {
    /// The value value.
    Alias {
        /// The alias name.
        alias: String,
        /// The aliased target.
        target: String,
        /// Whether the directive is global.
        global: bool,
        /// The namespace the directive is declared in, read as `Plain`'s.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        namespace: String,
    },
    /// The value value.
    Plain {
        /// The imported namespace text.
        text: String,
        /// Whether the directive is global.
        global: bool,
        /// The namespace the directive is declared in; `""` (compilation-unit
        /// level) when absent, which is also how a fragment cached before the
        /// key existed reads.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        namespace: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Represents `FragRef`.
pub struct FragRef {
    /// The kind value.
    pub kind: String,
    /// The name value.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The qualified value.
    pub qualified: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// The member value.
    pub member: Option<String>,
    /// The line value.
    pub line: usize,
    /// Always serialized, including when `null` (imports refs) -- NOT
    /// `skip_serializing_if`, unlike `qualified`/`member` which are omitted
    /// entirely when absent. See extract.rs's `RefRecord` doc comment.
    pub namespace: Option<String>,
    #[serde(
        default,
        rename = "typeArgCount",
        skip_serializing_if = "Option::is_none"
    )]
    /// The type arg count value.
    pub type_arg_count: Option<usize>,
    /// Type-certainty flag (see extract.rs's `RefRecord`). Serialized last and
    /// only when `true`; an absent key reads back as false, which also makes
    /// an older fragment JSON parse safely.
    #[serde(default, skip_serializing_if = "is_false")]
    pub generic: bool,
    /// Receiver fact (see extract.rs's `RefRecord`). Appended AFTER `generic`,
    /// and set only when a fact actually fired -- so it serializes last and
    /// only when present, and an absent key reads back as "no fact", the safe
    /// default.
    #[serde(
        default,
        rename = "receiverType",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_type: Option<String>,
    /// The callee arg count (see extract.rs's `RefRecord`). Appended AFTER
    /// `receiverType`, set only when the member access was the callee of an
    /// invocation -- so it serializes last and only when present, and an
    /// absent key reads back as "not a call", which is what keeps a property
    /// read out of the extension tier.
    #[serde(default, rename = "argCount", skip_serializing_if = "Option::is_none")]
    pub arg_count: Option<usize>,
    /// Receiver generic-arg descriptors (see extract.rs's `RefRecord`). Appended
    /// LAST, after `argCount`, set only when the receiver's DECLARED type was
    /// generic -- an absent key reads back as "not generic", which is what
    /// makes a generic-vs-non-generic pairing fail to unify.
    #[serde(
        default,
        rename = "receiverArgs",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_args: Option<Vec<String>>,
    /// Enclosing-type stack (see extract.rs's `RefRecord`). Appended LAST, after
    /// `receiverArgs`, and set only when non-empty. A Vec rather than an Option
    /// because empty and absent mean the same thing here -- a ref at namespace
    /// level and an older cached fragment both read back as "no enclosing
    /// type", which is what keeps them off the step.
    #[serde(default, rename = "outerTypes", skip_serializing_if = "Vec::is_empty")]
    pub outer_types: Vec<String>,
    /// Generic-arg descriptors for a 'ctor-param' ref (see extract.rs's
    /// `RefRecord`). Appended LAST of all, after `outerTypes`, and set only when
    /// the parameter's type was generic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// (See extract.rs's `RefRecord`.) The type whose PROPERTY the
    /// qualifier's last segment is, for a two-segment chain whose head the
    /// enclosing scope could type. Appended after `args`, and never present
    /// alongside `receiverType`.
    #[serde(
        default,
        rename = "receiverPropertyOwner",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_property_owner: Option<String>,
    /// (See extract.rs's `RefRecord`.) The type whose METHOD a
    /// `var x = Q.M(...)` initializer called, and that method's name. Appended
    /// LAST of all, always as a pair, and never alongside `receiverType`: an
    /// absent pair reads back as "no call fact", which is what leaves the local
    /// taken-but-unknown.
    #[serde(
        default,
        rename = "receiverCallOwner",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_call_owner: Option<String>,
    #[serde(
        default,
        rename = "receiverCallMember",
        skip_serializing_if = "Option::is_none"
    )]
    /// The receiver call member value.
    pub receiver_call_member: Option<String>,
    /// `true` for a `base.` qualifier -- the member lookup starts at the
    /// enclosing type's bases and never considers the enclosing type
    /// itself (see `extract.rs`'s `RefRecord`). Appended LAST of all, and
    /// omitted when `false` -- an absent key reads back as `false`, the
    /// same as a plain `this.` receiver and as every ref kind that never
    /// sets it, and also what makes a v15 cached fragment parse safely.
    #[serde(default, rename = "receiverBase", skip_serializing_if = "is_false")]
    pub receiver_base: bool,
    /// `true` when `receiverCallOwner`/`receiverCallMember` came from an
    /// AWAITED call (see `extract.rs`'s `RefRecord`). Appended LAST of all,
    /// after `receiverBase`, and omitted when `false` -- an absent key reads
    /// back as `false`, the same as an unawaited call fact and as every ref
    /// kind that never sets it, which is also what lets a cached fragment
    /// from before this field existed parse safely with no cache-version
    /// bump: it simply reads back as "not awaited", the same answer the
    /// resolver gave before this field existed.
    #[serde(default, rename = "receiverAwaited", skip_serializing_if = "is_false")]
    pub receiver_awaited: bool,
    /// `true` when this ref's qualifier is a bare identifier for which the
    /// enclosing MEMBER's own fact table (locals, parameters, lambda
    /// parameters, patterns, `out` designations) holds ANY entry for the
    /// name, typed or taken-but-unknown (see `extract.rs`'s `RefRecord` and
    /// `Scope::has_local_fact`). Read ONLY by the bare-identifier
    /// field/property fallback: a member-scoped name always shadows a
    /// same-named field, whether or not anything vouches for its type, so
    /// that fallback never runs when this is `true`. `false` for every
    /// dotted or generic qualifier, for `this.`/`base.` (never asked of the
    /// enclosing scope's local table at all), and for every ref kind but
    /// `uses-member`. Appended LAST of all, after `receiverAwaited`, and
    /// omitted when `false` -- an absent key reads back as `false`, the
    /// same as every ref kind that never sets it, which is also what lets a
    /// cached fragment from before this field existed parse safely with no
    /// cache-version bump.
    #[serde(default, rename = "receiverLocal", skip_serializing_if = "is_false")]
    pub receiver_local: bool,
    /// Set when this ref's qualifier is an untyped lambda parameter whose
    /// type is a delegate parameter of some OTHER callee (see extract.rs's
    /// `RefRecord`). Never present alongside `receiverType` or
    /// `receiverCallOwner`. Appended LAST of all, after `receiverLocal`,
    /// omitted when absent. Joined the schema with the v18 cache bump: a
    /// v17 fragment read back carries none, and every untyped-lambda
    /// callee-slot lookup this field backs would silently see no
    /// candidate.
    #[serde(
        default,
        rename = "receiverLambda",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_lambda: Option<FragLambdaSlot>,
    /// `true` when `receiverType` came off a declaration whose own type
    /// node carried a `?` (see extract.rs's `RefRecord`). Appended LAST of
    /// all, after `receiverLambda`, and omitted when `false` -- an absent
    /// key reads back as `false`, the same as a non-nullable receiver and
    /// as every ref kind that never sets it. Joined the schema with the
    /// v20 cache bump: a v19 fragment read back carries none, so a
    /// `T?` receiver's own `Nullable<T>.Value`/`HasValue`/
    /// `GetValueOrDefault` unwrap would silently keep resolving against
    /// `T`'s own same-named member.
    #[serde(default, rename = "receiverNullable", skip_serializing_if = "is_false")]
    pub receiver_nullable: bool,
    /// The parameter count of each delegate-shaped argument of the
    /// invocation this ref is the callee of -- a lambda literal, or a
    /// local function passed as a method group (see extract.rs's
    /// `RefRecord`). Appended LAST of all, after `receiverNullable`,
    /// omitted when absent. Joined the schema with the v20 cache bump: a
    /// v19 fragment read back carries none, and a candidate whose delegate
    /// parameter shape the call's own argument cannot fill would silently
    /// keep earning a precise edge.
    #[serde(
        default,
        rename = "lambdaArgArity",
        skip_serializing_if = "Option::is_none"
    )]
    pub lambda_arg_arity: Option<Vec<Option<usize>>>,
    /// The length of the type-argument list written on the invoked member
    /// itself (see extract.rs's `RefRecord`), as opposed to `typeArgCount`,
    /// the qualifier's. Appended LAST of all, after `lambdaArgArity`,
    /// omitted when absent. Joined the schema with the v26 cache bump: a
    /// v25 fragment read back carries none, so a call written with a
    /// type-argument list would keep binding an overload of another
    /// type-parameter count.
    #[serde(
        default,
        rename = "methodTypeArgCount",
        skip_serializing_if = "Option::is_none"
    )]
    pub method_type_arg_count: Option<usize>,
    /// Per argument position of the same invocation, a positional lambda
    /// literal's shape (see extract.rs's `RefRecord`). Appended LAST of
    /// all, after `methodTypeArgCount`, omitted when absent. Joined the
    /// schema with the v27 cache bump.
    #[serde(
        default,
        rename = "lambdaArgShape",
        skip_serializing_if = "Option::is_none"
    )]
    pub lambda_arg_shape: Option<Vec<Option<FragLambdaShape>>>,
    /// The receiver declaration's written qualified type path (see
    /// extract.rs's `RefRecord`), set only when that declaration wrote one.
    /// Appended LAST of all, after `lambdaArgShape`, and omitted when
    /// absent. Joined the schema with the v28 cache bump: a v27 fragment
    /// read back carries none, so a receiver declared `Outer.Type` would
    /// keep resolving through its bare last segment, which the ladder's
    /// using and graph-wide-uniqueness steps answer with whichever
    /// same-named type they reach first.
    #[serde(
        default,
        rename = "receiverTypeQualified",
        skip_serializing_if = "Option::is_none"
    )]
    pub receiver_type_qualified: Option<String>,
    /// Per written value argument. Null slots are deliberately unknown.
    #[serde(default, rename = "argTypes", skip_serializing_if = "Option::is_none")]
    pub arg_types: Option<Vec<Option<FragArgType>>>,
    /// The parser start point of the reference, from the v52 cache on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
    /// Absence and invalid optional data retain unknown lexical authority.
    #[serde(
        default,
        rename = "typeParameter",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "optional_type_parameter"
    )]
    pub type_parameter: Option<bool>,
    /// A call written without a receiver: its lookup starts at the enclosing
    /// type and may continue in the types around it. Appended LAST of all,
    /// after `typeParameter`, and omitted when false.
    #[serde(default, rename = "unqualifiedCall", skip_serializing_if = "is_false")]
    pub unqualified_call: bool,
    /// A name read as a value without a receiver, with the lookup of
    /// `unqualified_call`. Appended LAST of all, after it, and omitted when
    /// false.
    #[serde(default, rename = "unqualifiedRead", skip_serializing_if = "is_false")]
    pub unqualified_read: bool,
    /// Whether that name stands in front of a `.`, where it can name a type.
    /// Appended LAST of all, after `unqualifiedRead`, and omitted when false.
    #[serde(default, rename = "readAsQualifier", skip_serializing_if = "is_false")]
    pub read_as_qualifier: bool,
}

fn optional_type_parameter<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<bool>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool())
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

pub(crate) fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One declared member, with the line its own NAME token sits on.
///
/// Field order (`name`, `kind`, `line`, `owner`) is significant, and `owner`
/// is omitted when empty -- which is how
/// a markup or resource key, owned by no C# type, serializes with three fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FragName {
    /// The name value.
    pub name: String,
    /// The kind value.
    pub kind: String,
    /// The line value.
    pub line: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    /// The owner value.
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Represents `Fragment`.
pub struct Fragment {
    /// The defs value.
    pub defs: Vec<FragDef>,
    /// The usings value.
    pub usings: Vec<FragUsing>,
    /// The refs value.
    pub refs: Vec<FragRef>,
    /// Appended LAST, after `refs`. Always serialized, like its
    /// three siblings: a fragment's top-level arrays are a fixed shape, and
    /// only the fields INSIDE a record follow the omit-when-empty rule.
    #[serde(default)]
    pub names: Vec<FragName>,
    /// The file's two-type-argument DI service registrations -- see
    /// `FragRegistration`. Appended LAST, after `names`, and omitted when
    /// empty (unlike its four siblings above, which pre-date the
    /// omit-when-empty convention): a file recording none serializes exactly
    /// as it did before this field existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registrations: Vec<FragRegistration>,
    /// The file's message-bus publish-site facts -- see `FragPublish`.
    /// Appended LAST, after `registrations`, and omitted when empty.
    /// Joined the schema with the v20 cache bump: a v19 fragment read back
    /// carries none, so every publish-site fact from an unchanged file
    /// would silently disappear from a reused cache.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub publishes: Vec<FragPublish>,
    /// The file's one-type-argument handler registrations, appended LAST
    /// after `publishes` and omitted when empty. Joined the schema with the
    /// v21 cache bump: a v20 fragment read back carries none, so a
    /// repository's own handler vocabulary would be underivable from a
    /// reused cache.
    #[serde(
        default,
        rename = "handlerRegistrations",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub handler_registrations: Vec<FragHandlerRegistration>,
    /// The file's provisional transport sites, appended LAST after
    /// `handlerRegistrations` and omitted when empty. Joined the schema with
    /// the v41 cache bump.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transport: Vec<crate::transport::TransportSite>,
}

/// An external Angular template's fragment: the scan of the file alone.
/// Which component the template belongs to is decided at graph time, so an
/// edit to only the template moves only this file's cache key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HtmlFragment {
    /// The routing tag, always `1` and always FIRST, as `ts` is for a TS
    /// fragment.
    pub html: u8,
    /// The reads no template local hides, omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<crate::ngtemplate::TemplateRead>,
    /// The scanner's own gaps, omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<crate::ngtemplate::TemplateGap>,
}

impl HtmlFragment {
    /// The fragment of one template scan.
    pub fn from_scan(scan: crate::ngtemplate::TemplateScan) -> Self {
        HtmlFragment {
            html: 1,
            reads: scan.reads,
            gaps: scan.gaps,
        }
    }
}

/// The four shapes a cached fragment can have. Each rel is keyed to
/// whichever shape the file's grammar produced; a required key tells them
/// apart, on disk and at the resolver's door. Untagged, TS first, template
/// last: a TS fragment carries `ts`, a C#/markup fragment carries `usings`
/// (and `defs`, `refs`), a Rust fragment carries `rs`, and a template
/// fragment carries `html` and none of the others' required keys. Each arm
/// fails on the other shapes, so the discrimination is total in every
/// direction, never a first-match-wins guess.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AnyFragment {
    /// Represents `Ts`.
    Ts(extract::TsFragment),
    /// Represents `Cs`.
    Cs(Fragment),
    /// A Rust fragment: items with spans, no references.
    Rs(extract::RsFragment),
    /// An external Angular template: reads and gaps, no defs.
    Html(HtmlFragment),
}

impl From<Fragment> for AnyFragment {
    fn from(f: Fragment) -> Self {
        AnyFragment::Cs(f)
    }
}

impl From<extract::TsFragment> for AnyFragment {
    fn from(f: extract::TsFragment) -> Self {
        AnyFragment::Ts(f)
    }
}

impl From<extract::RsFragment> for AnyFragment {
    fn from(f: extract::RsFragment) -> Self {
        AnyFragment::Rs(f)
    }
}

impl From<HtmlFragment> for AnyFragment {
    fn from(f: HtmlFragment) -> Self {
        AnyFragment::Html(f)
    }
}
