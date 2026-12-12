use super::super::{extract_ts_file, TsFragment};
use crate::parse::TsGrammar;

fn fragment(source: &str) -> TsFragment {
    extract_ts_file(source, TsGrammar::Tsx).unwrap().fragment
}

#[test]
fn nested_declarations_ac_1_callable_and_block_declaration_occurrences() {
    let multiline = fragment("function Outer() {\n const nested = () => {\n  return 1;\n };\n}\n");
    let inner = multiline.defs.iter().find(|d| d.name == "nested").unwrap();
    assert_eq!((inner.line, inner.end_line), (2, 4));
    let outer = multiline.defs.iter().find(|d| d.name == "Outer").unwrap();
    assert_eq!((outer.line, outer.end_line), (1, 5));

    let f = fragment("function UploadStep() { const onDrop = () => {}; { let count = 0; } function* rows() {} class Local {} interface Shape {} type Key = string; enum Mode { One } }");
    for (name, kind) in [
        ("onDrop", "const"),
        ("count", "const"),
        ("rows", "function"),
        ("Local", "class"),
        ("Shape", "interface"),
        ("Key", "type"),
        ("Mode", "enum"),
    ] {
        let d = f
            .defs
            .iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(d.kind, kind);
        assert!(d.local);
        assert_eq!(d.line, 1);
        assert_eq!(d.end_line, 1);
    }
}

#[test]
fn nested_declarations_ac_2_sibling_and_same_line_occurrences_survive() {
    let f = fragment("function A() { { const work = () => {}; } { const work = () => {}; } } function B() { const work = () => {}; }");
    assert_eq!(f.defs.iter().filter(|d| d.name == "work").count(), 3);
}

#[test]
fn nested_declarations_ac_3_intake_contains_both_dependencies() {
    let f = fragment("function UploadStep() { const createInitialData = async (file) => {}; const onDrop = async (file) => { await createInitialData(file); }; return <Dropzone onDrop={onDrop} />; }");
    assert_eq!(
        f.refs
            .iter()
            .filter(|r| r.name == "createInitialData" && r.kind == "call")
            .count(),
        1
    );
    assert_eq!(
        f.refs
            .iter()
            .filter(|r| r.name == "onDrop" && r.kind == "value-use")
            .count(),
        1
    );
}

fn targets(f: &TsFragment) -> Vec<(String, String, usize)> {
    use super::super::ts_lexical_types::TsLexicalTarget;
    let lexical = f.lexical.as_ref().unwrap();
    f.refs
        .iter()
        .zip(&lexical.reference_bindings)
        .filter_map(|(r, binding)| {
            let key = (*binding)?;
            let target = match &lexical.bindings[key].target {
                TsLexicalTarget::Declaration(i) => lexical.declarations[*i].clone(),
                TsLexicalTarget::Import(name) => format!("import:{name}"),
                TsLexicalTarget::Blocked => return None,
            };
            Some((r.kind.clone(), target, r.line))
        })
        .collect()
}

#[test]
fn nested_declarations_ac_4_direct_values_at_file_and_nested_scope() {
    for prefix in ["", "function Container() {"] {
        let suffix = if prefix.is_empty() { "" } else { "}" };
        let f = fragment(&format!("{prefix} const onDrop = () => {{}}; const one = <Dropzone onDrop={{onDrop}} />; const two = <Dropzone onDrop={{((onDrop))}} />; const obj = {{onDrop, handler: onDrop, wrapped: ((onDrop))}}; {suffix}"));
        let rows: Vec<_> = targets(&f)
            .into_iter()
            .filter(|r| r.0 == "value-use")
            .collect();
        assert_eq!(rows.len(), 5, "{rows:?}");
        let expected = if prefix.is_empty() {
            "onDrop"
        } else {
            "Container.onDrop"
        };
        assert!(rows.iter().all(|r| r.1 == expected));
    }
    let f = fragment("import { shared } from './shared'; function Outer() { const local = 1; return () => ({shared, local}); }");
    assert_eq!(
        targets(&f),
        vec![
            ("value-use".into(), "import:shared".into(), 1),
            ("value-use".into(), "Outer.local".into(), 1)
        ]
    );
}

#[test]
fn nested_declarations_ac_5_excluded_containers_do_not_manufacture_values() {
    let f = fragment("const onDrop = () => {}; const obj = {onDrop() {}, [onDrop]: 1, ...onDrop, handler: obj.onDrop}; const {key: alias = onDrop} = obj; send(onDrop); onDrop; onDrop = other; const view = <Dropzone a={onDrop ? onDrop : other} b={obj.onDrop} c={((obj.onDrop))} d={() => onDrop} e={onDrop()} {...onDrop} />;");
    assert!(f.refs.iter().all(|r| r.kind != "value-use"), "{:?}", f.refs);
    assert_eq!(
        f.refs
            .iter()
            .filter(|r| r.kind == "call" && r.name == "onDrop")
            .count(),
        1
    );
    let f = fragment(
        "const onDrop = () => {}; const obj = {handler: (() => onDrop), wrapped: ((onDrop()))};",
    );
    assert!(f.refs.iter().all(|r| r.kind != "value-use"));
    assert_eq!(targets(&f).len(), 1);
}

#[test]
fn nested_declarations_ac_6_nearest_bindings_and_non_def_blockers() {
    let f = fragment("import {work} from './work'; function A() { const work = () => {}; const wrapped = useCallback(() => work(), []); return () => ({work}); } function B(work) { work(); } function C({work}) { work(); } function D() { work(); let work; } function E() { { var work = () => {}; } work(); } function F() { try {} catch(work) { work(); } work(); }");
    assert_eq!(
        targets(&f),
        vec![
            ("call".into(), "A.work".into(), 1),
            ("value-use".into(), "A.work".into(), 1),
            ("call".into(), "D.work".into(), 1),
            ("call".into(), "E.work".into(), 1),
            ("call".into(), "import:work".into(), 1),
        ]
    );
}

#[test]
fn nested_declarations_ac_6_loop_duplicates_types_and_namespace_refuse_fallback() {
    let f = fragment("import * as Ns from './ns'; import type {TypeOnly} from './ns'; function A(Ns) { Ns.work(); } function B() { const work = () => {}; const work = () => {}; work(); } function C() { type Shape = {}; interface Marker {} Shape(); Marker(); TypeOnly(); } function D() { for (let Ns of []) { Ns.work(); } Ns.work(); }");
    assert_eq!(targets(&f), vec![("call".into(), "import:Ns".into(), 1)]);
    let f = fragment("const work = () => {}; function Broken({work, }) { const = ; work(); }");
    assert!(f.refs.is_empty(), "{:?}", targets(&f));
}

#[test]
fn nested_declarations_ac_7_identifier_lines_and_same_line_multiplicity() {
    let f = fragment("function Outer() {\r\n const onDrop = () => {};\r\n const object = {\r\n   handler:\r\n   ((\r\n    onDrop\r\n   )), onDrop, second: onDrop\r\n };\r\n return <Dropzone\r\n   onDrop={((\r\n    onDrop\r\n   ))} />;\r\n}");
    assert_eq!(
        targets(&f),
        vec![
            ("value-use".into(), "Outer.onDrop".into(), 6),
            ("value-use".into(), "Outer.onDrop".into(), 7),
            ("value-use".into(), "Outer.onDrop".into(), 7),
            ("value-use".into(), "Outer.onDrop".into(), 11),
        ]
    );
}

#[test]
fn nested_declarations_ac_1_eight_extensions_and_callable_contexts() {
    for ext in ["ts", "mts", "cts", "tsx", "js", "jsx", "mjs", "cjs"] {
        let source = "const Arrow = () => { const plain = 1; const {one: alias, ...rest} = {}; let [first, second = 2] = []; function* rows() {} }; const Expression = function() { class Local {} const wrapped = useCallback(() => { const deep = 1; return {deep}; }, []); };";
        let grammar = crate::parse::ts_grammar_for(&format!("source.{ext}")).unwrap();
        let f = extract_ts_file(source, grammar).unwrap().fragment;
        for name in [
            "plain", "alias", "rest", "first", "second", "rows", "Local", "wrapped", "deep",
        ] {
            assert!(
                f.defs.iter().any(|d| d.name == name && d.local),
                "{ext}: {name}"
            );
        }
        let paths = &f.lexical.as_ref().unwrap().declarations;
        assert!(paths.contains(&"Expression.wrapped.deep".to_string()));
    }
    let f = fragment("function Outer() { abstract class Base {} interface Shape {} type Name = string; enum Mode {One} }");
    for name in ["Base", "Shape", "Name", "Mode"] {
        assert!(f.defs.iter().any(|d| d.name == name));
    }
}

#[test]
fn nested_declarations_ac_6_named_class_expression_blocks_outer_import() {
    let f = fragment("import {Shadow} from './source'; const Holder = class Shadow { method() { Shadow(); } }; Shadow();");
    assert_eq!(
        targets(&f),
        vec![("call".into(), "import:Shadow".into(), 1)]
    );
}

#[test]
fn nested_declarations_ac_6_exported_require_without_import_record_is_a_value_binding() {
    let f = fragment("export const Created = require('./factory'); Created();");
    assert_eq!(targets(&f), vec![("call".into(), "Created".into(), 1)]);
}

#[test]
fn nested_declarations_ac_6_unresolved_import_selection_never_retries_local_defs() {
    let f =
        fragment("const Factory = require('./missing'); module.exports = {Factory}; Factory();");
    let graph = crate::tsgraph::resolve_ts_graph(&[("source.tsx".into(), f)], &Default::default());
    assert!(graph.defs.iter().any(|d| d.name == "Factory"));
    assert!(
        graph.edges.iter().all(|e| !matches!(
            e,
            crate::graph::Edge::Call { .. } | crate::graph::Edge::ValueUse { .. }
        )),
        "{:?}",
        graph.edges
    );
}

#[test]
fn nested_declarations_ac_6_uncertain_identifier_spelling_and_dynamic_scope_refuse() {
    let f = fragment(
        r"import {work} from './source'; function A() { const \u0077ork = () => {}; work(); } work();",
    );
    assert_eq!(targets(&f), vec![("call".into(), "import:work".into(), 1)]);
    let f = fragment("function work() {} with (object) { work(); } work();");
    assert_eq!(targets(&f), vec![("call".into(), "work".into(), 1)]);
}

#[test]
fn nested_declarations_ac_6_namespace_bindings_block_without_adding_definitions() {
    let f = fragment("import {work} from './source'; namespace Box { const work = () => {}; work(); function Inner() { work(); } } namespace Other { work(); } work();");
    assert!(f.defs.is_empty(), "{:?}", f.defs);
    assert_eq!(
        targets(&f),
        vec![("call".into(), "import:work".into(), 1); 2]
    );
    let f = fragment(
        "import {work} from './source'; namespace Box { { var work = () => {}; } work(); } work();",
    );
    assert!(f.defs.is_empty(), "{:?}", f.defs);
    assert_eq!(targets(&f), vec![("call".into(), "import:work".into(), 1)]);
}
