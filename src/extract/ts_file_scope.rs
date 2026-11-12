use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::point::{Extent, Point};
use super::text::{semantic_named_children as named_children, text};
use super::ts_fragment_types::TsFragmentDef;
use super::ts_purpose::{ts_declared_name, ts_pattern_names};
use super::ts_string_value::string_value;

#[derive(Debug, Clone)]
pub(super) struct TsDecl {
    pub kind: &'static str,
    pub line: usize,
    pub end_line: usize,
    pub extent: Extent,
    require_bound: bool,
}

pub(super) struct TsDecls {
    pub by_name: HashMap<String, TsDecl>,
    pub order: Vec<String>,
}

impl TsDecls {
    fn new() -> Self {
        Self {
            by_name: HashMap::new(),
            order: Vec::new(),
        }
    }

    fn add(&mut self, name: String, kind: &'static str, extent: Extent, require_bound: bool) {
        if name.is_empty() || self.by_name.contains_key(&name) {
            return;
        }
        self.order.push(name.clone());
        self.by_name.insert(
            name,
            TsDecl {
                kind,
                line: extent.start.line(),
                end_line: extent.end.line(),
                extent,
                require_bound,
            },
        );
    }

    fn add_declaration(&mut self, node: Node, src: &[u8], admit_require_bound: bool) {
        let Some(kind) = ts_decl_kind(node) else {
            return;
        };
        if kind == "const" {
            for declarator in named_children(node) {
                if declarator.kind() != "variable_declarator" {
                    continue;
                }
                let require_bound = require_spec(declarator, src).is_some();
                if require_bound && !admit_require_bound {
                    continue;
                }
                let name_node = declarator.child_by_field_name("name");
                let extent = Extent {
                    start: Point::start_of(name_node.unwrap_or(declarator)),
                    end: Point::end_of(declarator),
                };
                for name in ts_pattern_names(name_node, src) {
                    self.add(name, kind, extent, require_bound);
                }
            }
        } else {
            let extent = Extent {
                start: Point::start_of(node),
                end: Point::end_of(node),
            };
            self.add(ts_declared_name(node, src), kind, extent, false);
        }
    }
}

pub(super) fn ts_decl_kind(node: Node) -> Option<&'static str> {
    match node.kind() {
        "class_declaration" | "abstract_class_declaration" => Some("class"),
        "function_declaration" | "generator_function_declaration" => Some("function"),
        "interface_declaration" => Some("interface"),
        "type_alias_declaration" => Some("type"),
        "enum_declaration" => Some("enum"),
        "lexical_declaration" | "variable_declaration" => Some("const"),
        _ => None,
    }
}

pub(super) fn require_spec(declarator: Node, src: &[u8]) -> Option<String> {
    let value = declarator.child_by_field_name("value")?;
    if value.kind() != "call_expression" {
        return None;
    }
    let function = value.child_by_field_name("function")?;
    if function.kind() != "identifier" || text(function, src) != "require" {
        return None;
    }
    let first = named_children(value.child_by_field_name("arguments")?)
        .into_iter()
        .next()?;
    if first.kind() != "string" {
        return None;
    }
    string_value(first, src)
}

fn declaration_of(stmt: Node) -> Node {
    if stmt.kind() == "export_statement" {
        stmt.child_by_field_name("declaration").unwrap_or(stmt)
    } else {
        stmt
    }
}

fn iife_body(mut expr: Node) -> Option<Node> {
    if expr.kind() == "parenthesized_expression" {
        expr = named_children(expr).into_iter().next()?;
    }
    if expr.kind() != "call_expression" {
        return None;
    }
    let mut callee = expr.child_by_field_name("function")?;
    if callee.kind() == "parenthesized_expression" {
        callee = named_children(callee).into_iter().next()?;
    }
    if !matches!(callee.kind(), "function_expression" | "arrow_function") {
        return None;
    }
    let body = callee.child_by_field_name("body")?;
    (body.kind() == "statement_block").then_some(body)
}

fn statement_iife(stmt: Node) -> Option<Node> {
    let expr = named_children(stmt).into_iter().next()?;
    if expr.kind() == "assignment_expression" {
        iife_body(expr.child_by_field_name("right")?)
    } else {
        iife_body(expr)
    }
}

fn bodies_at_level(container: Node) -> Vec<Node> {
    let mut bodies = Vec::new();
    for stmt in named_children(container) {
        if stmt.kind() == "expression_statement" {
            if let Some(body) = statement_iife(stmt) {
                bodies.push(body);
            }
        }
        let decl = declaration_of(stmt);
        if matches!(decl.kind(), "lexical_declaration" | "variable_declaration") {
            for d in named_children(decl) {
                if d.kind() == "variable_declarator" {
                    if let Some(body) = d.child_by_field_name("value").and_then(iife_body) {
                        bodies.push(body);
                    }
                }
            }
        }
    }
    bodies
}

struct IifeBinding {
    body: (usize, usize),
    declaration: TsDecl,
}

pub(super) struct IifeBindings {
    by_name: HashMap<String, Vec<IifeBinding>>,
}

impl IifeBindings {
    fn new() -> Self {
        Self {
            by_name: HashMap::new(),
        }
    }

    fn record(&mut self, body: Node, src: &[u8]) {
        let mut declarations = TsDecls::new();
        for stmt in named_children(body) {
            declarations.add_declaration(stmt, src, true);
        }
        // A repeated var declaration must not hide a literal require in the same body.
        for name in require_bound_names(body, src) {
            if let Some(decl) = declarations.by_name.get_mut(&name) {
                decl.require_bound = true;
            }
        }
        for (name, declaration) in declarations.by_name {
            self.by_name.entry(name).or_default().push(IifeBinding {
                body: (body.start_byte(), body.end_byte()),
                declaration,
            });
        }
    }

    pub(super) fn admits(&self, name: &str, at: Node, retained: Option<Extent>) -> bool {
        let selected = self.by_name.get(name).and_then(|bindings| {
            bindings
                .iter()
                .filter(|b| b.body.0 <= at.start_byte() && at.end_byte() <= b.body.1)
                .max_by_key(|b| b.body.0)
        });
        selected.is_none_or(|binding| {
            !binding.declaration.require_bound && retained == Some(binding.declaration.extent)
        })
    }
}

fn require_bound_names(body: Node, src: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    for stmt in named_children(body) {
        if !matches!(stmt.kind(), "lexical_declaration" | "variable_declaration") {
            continue;
        }
        for declarator in named_children(stmt) {
            if declarator.kind() != "variable_declarator" || require_spec(declarator, src).is_none()
            {
                continue;
            }
            names.extend(ts_pattern_names(
                declarator.child_by_field_name("name"),
                src,
            ));
        }
    }
    names
}

pub(super) struct TsFileScope {
    pub program: TsDecls,
    pub iife: TsDecls,
    pub iife_bindings: IifeBindings,
}

pub(super) fn file_scope_decls(program: Node, src: &[u8]) -> TsFileScope {
    let mut top = TsDecls::new();
    for stmt in named_children(program) {
        top.add_declaration(declaration_of(stmt), src, true);
    }
    let mut iife = TsDecls::new();
    let mut iife_bindings = IifeBindings::new();
    let mut pending = bodies_at_level(program);
    while !pending.is_empty() {
        pending.sort_by_key(Node::start_byte);
        let body = pending.remove(0);
        iife_bindings.record(body, src);
        for stmt in named_children(body) {
            // A require-bound declarator never becomes a definition, so it
            // must not reserve the first-wins slot of a same-name concrete
            // declaration in a sibling wrapper.
            iife.add_declaration(stmt, src, false);
        }
        pending.extend(bodies_at_level(body));
    }
    TsFileScope {
        program: top,
        iife,
        iife_bindings,
    }
}

pub(super) fn local_defs(
    scope: &TsFileScope,
    exported: &[String],
    imported: &HashSet<String>,
) -> Vec<TsFragmentDef> {
    let exported: HashSet<&str> = exported.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for (nested, table) in [(false, &scope.program), (true, &scope.iife)] {
        for name in &table.order {
            if exported.contains(name.as_str())
                || imported.contains(name)
                || (nested && scope.program.by_name.contains_key(name))
            {
                continue;
            }
            let decl = &table.by_name[name];
            if decl.require_bound {
                continue;
            }
            out.push(TsFragmentDef {
                name: name.clone(),
                kind: decl.kind.to_string(),
                line: decl.line,
                end_line: decl.end_line,
                local: true,
                start_at: Some(decl.extent.start),
                end_at: Some(decl.extent.end),
            });
        }
    }
    out
}
