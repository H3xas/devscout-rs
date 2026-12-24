// Purposes + def/ref candidates + enum-member defs, onto native tree-sitter
// behind the grammar seam in parse.rs. This is the AST-purpose and def/ref
// extractor; see offsets.rs for the span translation it depends on.
//
// Scope (purpose composition + graph-fragment extraction, run per file):
//   - purpose: a compact one-line signature of a file's namespace-level
//     types (class/interface/struct/record/enum), truncated to 200 UTF-16
//     code units.
//   - defs: namespace-level + nested types (id = dotted namespace, "+"
//     joined for nested-type chains) and enum members (id =
//     "<EnumFQN>.<Member>"), each with its public method names.
//   - usings: using directives, either {alias, target, global} (alias
//     form) or {text, global} (plain/static/global form).
//   - refs: uses-type / inherits / uses-member / imports candidates with
//     line + enclosing-namespace context.
//
// Def/ref extraction NEVER emits a byte offset or a column -- only the
// node's start row + 1 (a 1-based line number). The offset table exists to
// translate UTF-8-byte offsets/columns to UTF-16 code units; rows are
// unaffected by that translation, so nothing here needs OffsetTable -- an
// absence, not a gap.
//
// Split by concern, C# side first: `text` (tree-sitter/text primitives
// shared with the TypeScript-family extraction below), `types` (the C# data
// model -- DefRecord/RefRecord/UsingRecord/Extraction/NameRecord/Fact/
// LambdaSlot/PublishRecord), `refs` (building RefRecord candidates plus the
// type/generic descriptor primitives that feed them), `members` (raw
// per-member fact extraction: methods/properties/fields/bases/extension
// methods/test methods), `type_defs` (assembling DefRecord/NameRecord/
// UsingRecord instances from those raw facts), `bus` (message-bus
// publish-site facts and the nested base type-argument fact a generic
// consumer base needs), `delegate_args` (the parameter count a
// lambda-literal or local-function call argument brings to its call),
// `receivers` (the local/field fact tables a member-access qualifier
// resolves against), `lambdas` (untyped lambda-parameter slot typing),
// `qualifiers` (`Scope` and member-access qualifier resolution), `walk` (the
// top-level recursive-descent AST walk and its `extract` entry point),
// `dump` (the `extract-dump` subcommand).
// `json` holds the hand-rolled JSON serialisation for both the C# and the
// TS-family fragment shapes. `ts_purpose`, `ts_fragment_types` and
// `ts_fragment` hold the TypeScript-family purpose and reference-fact
// extraction. `rs_fragment_types` and `rs_fragment` hold the Rust item
// extraction: definitions with spans and a purpose, no references.
// `rs_attrs` reads a Rust item's outer attributes, `cfg_attr` included: the
// test mark and a module declaration's `path`.
// extraction.
mod argument_member_types;
mod argument_types;
mod bus;
mod bus_vocab;
mod delegate_args;
pub(crate) mod depth;
mod dump;
mod explicit_overloads;
mod json;
mod lambda_shape;
mod lambdas;
pub(crate) mod lookup_facts;
mod member_scope;
mod members;
pub(crate) mod own_member_calls;
mod own_member_reads;
mod point;
mod private_members;
mod qualifiers;
mod receivers;
mod refs;
mod rs_attrs;
mod rs_facts_types;
mod rs_fragment;
mod rs_fragment_types;
mod rs_macro_bind;
mod rs_macro_scan;
mod rs_paths;
mod rs_scope;
mod rs_sites;
mod rs_uses;
mod semantic_text;
pub(crate) mod text;
mod ts_component;
mod ts_file_scope;
mod ts_fragment;
mod ts_fragment_forms;
mod ts_fragment_types;
mod ts_lexical;
/// Serialized JS/TS lexical binding evidence.
pub mod ts_lexical_types;
mod ts_purpose;
pub(crate) mod ts_string_value;
mod ts_value_use;
mod type_arity_facts;
mod type_defs;
mod type_param_sites;
mod type_use;
mod types;
mod walk;

pub use dump::run_extract_dump;
pub use json::{extraction_to_json, ts_extraction_to_json};
pub use lookup_facts::LookupFacts;
pub use point::{Extent, Point};
pub use rs_facts_types::{RsBlock, RsImpl, RsModPath, RsRole, RsSite, RsUse};
pub use rs_fragment::extract_rs_file;
pub use rs_fragment_types::{RsFileExtraction, RsFragment, RsItem};
pub use ts_component::{TsComponent, TsMember, TsTemplateUrl};
pub use ts_fragment::{extract_ts_file, extract_ts_fragment, TsFileExtraction};
pub use ts_fragment_types::{
    TsBinding, TsDynamicImport, TsFragment, TsFragmentDef, TsImport, TsReexport, TsReexportName,
    TsRef,
};
pub use ts_purpose::{
    compose_hybrid_ts_purpose, extract_ts_purpose, extract_ts_purpose_with_heuristic,
};
pub use types::{
    is_reserved_method_params_key, ArgTypeRecord, DefRecord, DelegateSignature, EnclosingCallFact,
    ExtensionMethod, Extraction, Fact, HandlerRegistrationRecord, LambdaShape, LambdaSlot,
    NameRecord, OverloadTypeParamSites, PublishRecord, RefRecord, RegistrationRecord, UsingRecord,
    INTERPOLATED_ARG_DESCRIPTOR, INTERPOLATED_HANDLER_MARK,
};
pub use walk::extract;
pub(crate) use walk::try_extract;

#[cfg(test)]
mod tests;
