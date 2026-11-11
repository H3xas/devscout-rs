use super::*;

use crate::ngtemplate::GapReason;
use crate::parse::{parse_ts_js, utf16_bytes, utf16_units, TsGrammar};

const PROBE: &str = r##"import { a } from "@probe/lib/..\\..\\q\\secret";
import { b } from './x.y';
export { c } from "./c\x2fd";
export * from './e\
f';
const g = require("./g\\h");
import h = require('./i\u{2f}j');
const k = import("./k\\l");
const m = import(`./m\\n`);
import { n } from "./plain";
import { o } from './q\'r';
import { p } from "./s\0t";
import { q } from "./u\uD800v";
import { r } from "./w\qz";
"##;

// The four refused classes: a short hex escape, a code point above U+10FFFF, a
// lone surrogate and a string node the grammar marks with a parse error.
const REFUSED: [&str; 4] = [r#""\x4""#, r#""\u{110000}""#, r#""\uD800""#, "\"a\nb\""];

fn parsed(source: &str) -> TsFragment {
    let units = utf16_units(source);
    let tree = parse_ts_js(&units, TsGrammar::Typescript).expect("source parses");
    extract_ts_fragment(tree.root_node(), &utf16_bytes(&units))
}

fn purpose(source: &str) -> Option<String> {
    extract_ts_purpose(source, TsGrammar::Typescript)
}

fn spec_rows(imports: &[crate::extract::TsImport]) -> Vec<(usize, &str)> {
    imports.iter().map(|i| (i.line, i.spec.as_str())).collect()
}

#[test]
fn escaped_string_values_ac_3_each_specifier_form_records_the_decoded_value() {
    let fragment = parsed(PROBE);
    assert_eq!(
        spec_rows(&fragment.imports),
        [
            (1, "@probe/lib/..\\..\\q\\secret"),
            (2, "./x.y"),
            (6, "./g\\h"),
            (7, "./i/j"),
            (10, "./plain"),
            (11, "./q'r"),
            (12, "./s\0t"),
            (14, "./wqz"),
        ]
    );
    assert_eq!(fragment.imports[0].bindings[0].imported, "a");
    assert_eq!(
        fragment
            .reexports
            .iter()
            .map(|r| (r.line, r.spec.as_str()))
            .collect::<Vec<_>>(),
        [(3, "./c/d"), (4, "./ef")]
    );
    assert_eq!(
        fragment
            .dynamic_imports
            .iter()
            .map(|i| (i.line, i.spec.as_str()))
            .collect::<Vec<_>>(),
        [(8, "./k\\l"), (9, "./m\\n")]
    );
    assert_eq!(fragment.non_literal_dynamic_imports, 0);
}

#[test]
fn escaped_string_values_ac_2_a_refused_specifier_records_no_entry() {
    for literal in REFUSED {
        let fragment = parsed(&format!(
            "import {{ a }} from {literal};\n\
             export {{ b }} from {literal};\n\
             const c = require({literal});\n\
             import d = require({literal});\n\
             const e = import({literal});\n"
        ));
        assert!(fragment.imports.is_empty(), "{literal:?}");
        assert!(fragment.reexports.is_empty(), "{literal:?}");
        assert!(fragment.dynamic_imports.is_empty(), "{literal:?}");
        assert_eq!(fragment.non_literal_dynamic_imports, 1, "{literal:?}");
    }
}

#[test]
fn escaped_string_values_ac_4_import_bindings_record_the_decoded_name() {
    let fragment = parsed("import { \"a\\u002db\" as x, \"plain-name\" as y, z } from \"./m\";\n");
    assert_eq!(fragment.imports.len(), 1);
    assert_eq!(
        fragment.imports[0]
            .bindings
            .iter()
            .map(|b| (b.local.as_str(), b.imported.as_str()))
            .collect::<Vec<_>>(),
        [("x", "a-b"), ("y", "plain-name"), ("z", "z")]
    );
}

#[test]
fn escaped_string_values_ac_2_a_refused_import_binding_is_left_out() {
    for literal in REFUSED {
        let fragment = parsed(&format!(
            "import {{ {literal} as x, \"ok\" as y }} from \"./m\";\n"
        ));
        assert_eq!(fragment.imports.len(), 1, "{literal:?}");
        assert_eq!(fragment.imports[0].spec, "./m", "{literal:?}");
        assert_eq!(
            fragment.imports[0]
                .bindings
                .iter()
                .map(|b| (b.local.as_str(), b.imported.as_str()))
                .collect::<Vec<_>>(),
            [("y", "ok")],
            "{literal:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_4_reexport_names_record_the_decoded_name() {
    let source = "export { x as \"c\\x2dd\" };\n\
                  export { \"e\\u0066\" as g, h as \"i\\x6a\", \"plain\" } from \"./n\";\n";
    let fragment = parsed(source);
    assert_eq!(fragment.reexports.len(), 1);
    assert_eq!(fragment.reexports[0].spec, "./n");
    assert_eq!(
        fragment.reexports[0]
            .names
            .iter()
            .map(|n| (n.exported.as_str(), n.imported.as_str()))
            .collect::<Vec<_>>(),
        [("g", "ef"), ("ij", "h"), ("plain", "plain")]
    );
    assert_eq!(purpose(source), Some("reexports g, ij, plain".to_string()));
}

#[test]
fn escaped_string_values_ac_2_a_refused_reexport_name_is_left_out() {
    for literal in REFUSED {
        let fragment = parsed(&format!(
            "export {{ {literal} as g, h as {literal}, \"ok\" }} from \"./n\";\n"
        ));
        assert_eq!(fragment.reexports.len(), 1, "{literal:?}");
        assert_eq!(fragment.reexports[0].spec, "./n", "{literal:?}");
        assert!(!fragment.reexports[0].star, "{literal:?}");
        assert_eq!(
            fragment.reexports[0]
                .names
                .iter()
                .map(|n| (n.exported.as_str(), n.imported.as_str()))
                .collect::<Vec<_>>(),
            [("ok", "ok")],
            "{literal:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_4_a_namespace_export_records_the_decoded_name() {
    let fragment = parsed("export * as \"n\\u0073\" from \"./o\";\n");
    assert_eq!(fragment.reexports.len(), 1);
    assert_eq!(fragment.reexports[0].spec, "./o");
    assert_eq!(fragment.reexports[0].namespace.as_deref(), Some("ns"));
    assert_eq!(
        purpose("export * as \"n\\u0073\" from \"./o\";\n"),
        Some("reexports ns".to_string())
    );
}

#[test]
fn escaped_string_values_ac_2_a_refused_namespace_name_keeps_the_entry_without_a_star() {
    for literal in REFUSED {
        let fragment = parsed(&format!("export * as {literal} from \"./m\";\n"));
        assert_eq!(fragment.reexports.len(), 1, "{literal:?}");
        let entry = &fragment.reexports[0];
        assert_eq!(entry.spec, "./m", "{literal:?}");
        assert!(!entry.star, "{literal:?}");
        assert!(entry.names.is_empty(), "{literal:?}");
        assert!(entry.namespace.is_none(), "{literal:?}");
    }
}

#[test]
fn escaped_string_values_ac_4_a_default_export_clause_records_the_decoded_name() {
    let fragment = parsed("const x = 1;\nexport { x as \"default\" };\n");
    assert_eq!(fragment.default.as_deref(), Some("x"));
}

#[test]
fn escaped_string_values_ac_2_a_refused_default_name_gives_no_default() {
    for literal in REFUSED {
        let fragment = parsed(&format!("export {{ {literal} as default }};\n"));
        assert!(fragment.default.is_none(), "{literal:?}");
    }
}

#[test]
fn escaped_string_values_ac_4_a_cjs_export_key_records_the_decoded_name() {
    let source = "const x = 1;\nmodule.exports = { \"k\\x6c\": x, \"plain\": x };\n";
    assert_eq!(purpose(source), Some("const kl | const plain".to_string()));
}

#[test]
fn escaped_string_values_ac_2_a_refused_cjs_key_adds_no_entry() {
    for literal in REFUSED {
        let source = format!("const x = 1;\nmodule.exports = {{ {literal}: x, \"plain\": x }};\n");
        assert_eq!(
            purpose(&source),
            Some("const plain".to_string()),
            "{literal:?}"
        );
    }
}

#[test]
fn escaped_string_values_ac_4_a_component_key_and_member_record_the_decoded_name() {
    let source = "@Component({ templateUrl: './view\\x2ehtml' })\n\
                  export class Panel {\n\
                  'na\\x6de' = 1;\n\
                  }\n";
    let components = parsed(source).components;
    assert_eq!(components.len(), 1);
    assert_eq!(
        components[0].template_url.as_ref().map(|t| t.spec.as_str()),
        Some("./view.html")
    );
    assert_eq!(
        components[0]
            .members
            .iter()
            .map(|m| (m.name.as_str(), m.kind.as_str(), m.line))
            .collect::<Vec<_>>(),
        [("name", "field", 3)]
    );
}

#[test]
fn escaped_string_values_ac_2_a_refused_component_key_and_member_add_nothing() {
    for literal in REFUSED {
        let components = parsed(&format!(
            "@Component({{ {literal}: 1 }})\nexport class Panel {{\n{literal} = 1;\n}}\n"
        ))
        .components;
        assert_eq!(components.len(), 1, "{literal:?}");
        assert!(components[0].template_url.is_none(), "{literal:?}");
        assert!(components[0].gaps.is_empty(), "{literal:?}");
        assert!(components[0].members.is_empty(), "{literal:?}");
    }
}

#[test]
fn escaped_string_values_ac_2_a_refused_template_url_records_the_gap() {
    for literal in REFUSED {
        let source = format!("@Component({{ templateUrl: {literal} }})\nexport class Panel {{}}\n");
        let components = parsed(&source).components;
        assert_eq!(components.len(), 1, "{literal:?}");
        assert!(components[0].template_url.is_none(), "{literal:?}");
        assert_eq!(components[0].gaps.len(), 1, "{literal:?}");
        assert_eq!(
            components[0].gaps[0].reason,
            GapReason::TemplateUrlNonLiteral,
            "{literal:?}"
        );
    }
}
