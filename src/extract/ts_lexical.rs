use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::point::Point;
use super::text::{semantic_named_children as children, text};
use super::ts_file_scope::{require_spec, ts_decl_kind};
use super::ts_fragment_types::{TsFragmentDef, TsImport, TsRef};
use super::ts_lexical_types::{TsLexical, TsLexicalBinding, TsLexicalScope, TsLexicalTarget};
use super::ts_purpose::ts_declared_name;

struct Collector<'a> {
    src: &'a [u8],
    defs: &'a mut Vec<TsFragmentDef>,
    facts: TsLexical,
    legacy: usize,
    iife_bodies: &'a HashSet<usize>,
    iife_scopes: HashSet<usize>,
    opaque_scopes: HashSet<usize>,
}

impl Collector<'_> {
    fn frame(&mut self, node: Node, parent: Option<usize>, callable: bool) -> usize {
        let key = self.facts.scopes.len();
        self.facts.scopes.push(TsLexicalScope {
            parent,
            start: Point::start_of(node),
            end: Point::end_of(node),
            callable,
            uncertain: node.has_error() || node.is_missing(),
        });
        key
    }

    fn bind(&mut self, scope: usize, name: String, target: TsLexicalTarget) {
        if name.is_empty() {
            return;
        }
        if name.contains('\\') {
            self.facts.scopes[scope].uncertain = true;
        }
        if let Some(old) = self
            .facts
            .bindings
            .iter_mut()
            .find(|b| b.scope == scope && b.name == name)
        {
            old.target = TsLexicalTarget::Blocked;
        } else {
            self.facts.bindings.push(TsLexicalBinding {
                scope,
                name,
                target,
            });
        }
    }

    fn function_scope(&self, mut scope: usize) -> usize {
        while !self.facts.scopes[scope].callable {
            let Some(parent) = self.facts.scopes[scope].parent else {
                break;
            };
            scope = parent;
        }
        scope
    }

    fn indexable(&self, mut scope: usize) -> bool {
        loop {
            if self.opaque_scopes.contains(&scope) {
                return false;
            }
            match self.facts.scopes[scope].parent {
                Some(parent) => scope = parent,
                None => return true,
            }
        }
    }

    fn namespace(&mut self, node: Node, parent: usize, path: &str) {
        if let Some(name) = node.child_by_field_name("name") {
            self.bind(parent, text(name, self.src), TsLexicalTarget::Blocked);
        }
        let scope = self.frame(node, Some(parent), true);
        self.opaque_scopes.insert(scope);
        for child in children(node) {
            self.visit(child, scope, path);
        }
    }

    fn declaration(
        &mut self,
        node: Node,
        scope: usize,
        path: &str,
        name: String,
        kind: &str,
        type_only: bool,
    ) {
        let start = Point::start_of(node);
        let end = Point::end_of(node);
        let retained = self.defs[..self.legacy]
            .iter()
            .position(|d| d.name == name && d.start_at == Some(start) && d.end_at == Some(end));
        let key = retained.or_else(|| {
            if scope == 0 || name.is_empty() || !self.indexable(scope) {
                return None;
            }
            let key = self.defs.len();
            self.defs.push(TsFragmentDef {
                name: name.clone(),
                kind: kind.into(),
                line: start.line(),
                end_line: end.line(),
                local: true,
                start_at: Some(start),
                end_at: Some(end),
            });
            self.facts.declarations.push(qualified(path, &name));
            Some(key)
        });
        if !type_only {
            self.bind(
                scope,
                name,
                key.map_or(TsLexicalTarget::Blocked, TsLexicalTarget::Declaration),
            );
        }
    }

    fn variables(&mut self, node: Node, scope: usize, path: &str) {
        let owner = if node.kind() == "variable_declaration" {
            self.function_scope(scope)
        } else {
            scope
        };
        for d in children(node)
            .into_iter()
            .filter(|d| d.kind() == "variable_declarator")
        {
            let pattern = d.child_by_field_name("name");
            let names = pattern_names(pattern, self.src);
            let nested_path = if names.len() == 1 {
                qualified(path, &names[0])
            } else {
                path.into()
            };
            for name in names {
                if require_spec(d, self.src).is_some() && self.iife_scopes.contains(&scope) {
                    self.bind(owner, name, TsLexicalTarget::Blocked);
                    continue;
                }
                let start = pattern
                    .map(Point::start_of)
                    .unwrap_or_else(|| Point::start_of(d));
                let end = Point::end_of(d);
                let retained = self.defs[..self.legacy].iter().position(|v| {
                    v.name == name && v.start_at == Some(start) && v.end_at == Some(end)
                });
                let key = retained.or_else(|| {
                    if scope == 0 || !self.indexable(scope) {
                        return None;
                    }
                    let key = self.defs.len();
                    self.defs.push(TsFragmentDef {
                        name: name.clone(),
                        kind: "const".into(),
                        line: start.line(),
                        end_line: end.line(),
                        local: true,
                        start_at: Some(start),
                        end_at: Some(end),
                    });
                    self.facts.declarations.push(qualified(path, &name));
                    Some(key)
                });
                if scope == 0
                    && require_spec(d, self.src).is_some()
                    && self.facts.bindings.iter().any(|b| {
                        b.scope == 0
                            && b.name == name
                            && matches!(b.target, TsLexicalTarget::Import(_))
                    })
                {
                    continue;
                }
                self.bind(
                    owner,
                    name,
                    key.map_or(TsLexicalTarget::Blocked, TsLexicalTarget::Declaration),
                );
            }
            if let Some(pattern) = pattern {
                self.visit(pattern, scope, path);
            }
            if let Some(value) = d.child_by_field_name("value") {
                self.visit(value, scope, &nested_path);
            }
        }
    }

    fn callable(&mut self, node: Node, parent: usize, path: &str) {
        let scope = self.frame(node, Some(parent), true);
        let path = if node
            .child_by_field_name("body")
            .is_some_and(|b| self.iife_bodies.contains(&b.id()))
        {
            ""
        } else {
            path
        };
        if matches!(node.kind(), "function_expression" | "generator_function") {
            if let Some(name) = node.child_by_field_name("name") {
                self.bind(scope, text(name, self.src), TsLexicalTarget::Blocked);
            }
        }
        for field in ["parameters", "parameter"] {
            if let Some(params) = node.child_by_field_name(field) {
                for name in pattern_names(Some(params), self.src) {
                    self.bind(scope, name, TsLexicalTarget::Blocked);
                }
                self.visit(params, scope, path);
            }
        }
        if let Some(body) = node.child_by_field_name("body") {
            self.visit(body, scope, path);
        }
    }

    fn visit(&mut self, node: Node, mut scope: usize, path: &str) {
        let kind = node.kind();
        if matches!(kind, "internal_module" | "module") {
            self.namespace(node, scope, path);
            return;
        }
        if kind == "import_statement" && !self.indexable(scope) {
            self.facts.scopes[scope].uncertain = true;
        }
        if matches!(kind, "lexical_declaration" | "variable_declaration") {
            self.variables(node, scope, path);
            return;
        }
        if let Some(decl_kind) = ts_decl_kind(node) {
            let name = ts_declared_name(node, self.src);
            self.declaration(
                node,
                scope,
                path,
                name.clone(),
                decl_kind,
                matches!(decl_kind, "interface" | "type"),
            );
            let next = qualified(path, &name);
            if matches!(decl_kind, "function") {
                self.callable(node, scope, &next);
                return;
            }
            if decl_kind == "class" {
                scope = self.frame(node, Some(scope), false);
                for child in children(node) {
                    self.visit(child, scope, &next);
                }
            }
            return;
        }
        if kind == "class" {
            scope = self.frame(node, Some(scope), false);
            if let Some(name) = node.child_by_field_name("name") {
                self.bind(scope, text(name, self.src), TsLexicalTarget::Blocked);
            }
            for child in children(node) {
                self.visit(child, scope, path);
            }
            return;
        }
        if matches!(
            kind,
            "function_expression" | "generator_function" | "arrow_function" | "method_definition"
        ) {
            self.callable(node, scope, path);
            return;
        }
        if matches!(
            kind,
            "statement_block"
                | "for_statement"
                | "for_in_statement"
                | "catch_clause"
                | "switch_body"
                | "with_statement"
        ) {
            scope = self.frame(node, Some(scope), false);
            if self.iife_bodies.contains(&node.id()) {
                self.iife_scopes.insert(scope);
            }
        }
        if kind == "with_statement" {
            self.facts.scopes[scope].uncertain = true;
        }
        if kind == "catch_clause" {
            for name in pattern_names(node.child_by_field_name("parameter"), self.src) {
                self.bind(scope, name, TsLexicalTarget::Blocked);
            }
        }
        if kind == "for_in_statement" {
            self.loop_binding(node, scope, path);
        }
        for child in children(node) {
            self.visit(child, scope, path);
        }
    }

    fn loop_binding(&mut self, node: Node, scope: usize, path: &str) {
        let Some(left) = node.child_by_field_name("left") else {
            return;
        };
        let Some(kind) = node.child_by_field_name("kind") else {
            return;
        };
        let owner = if text(kind, self.src) == "var" {
            self.function_scope(scope)
        } else {
            scope
        };
        for name in pattern_names(Some(left), self.src) {
            self.declaration(left, owner, path, name, "const", false);
        }
    }
}

fn qualified(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.into()
    } else {
        format!("{path}.{name}")
    }
}

fn pattern_names(node: Option<Node>, src: &[u8]) -> Vec<String> {
    let Some(node) = node else { return Vec::new() };
    match node.kind() {
        "identifier" | "shorthand_property_identifier_pattern" => vec![text(node, src)],
        "formal_parameters" | "object_pattern" | "array_pattern" => children(node)
            .into_iter()
            .flat_map(|n| pattern_names(Some(n), src))
            .collect(),
        "required_parameter" | "optional_parameter" => pattern_names(
            node.child_by_field_name("pattern")
                .or_else(|| node.child_by_field_name("name")),
            src,
        ),
        "assignment_pattern" | "object_assignment_pattern" => {
            pattern_names(node.child_by_field_name("left"), src)
        }
        "pair_pattern" => pattern_names(node.child_by_field_name("value"), src),
        "rest_pattern" => pattern_names(children(node).into_iter().next(), src),
        _ => Vec::new(),
    }
}

fn allocate_paths(facts: &mut TsLexical, legacy: usize) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, path) in facts.declarations.iter().enumerate() {
        groups.entry(path.clone()).or_default().push(i);
    }
    for (path, indices) in groups {
        if indices.len() < 2 {
            continue;
        }
        for (offset, i) in indices.into_iter().enumerate() {
            if i >= legacy {
                facts.declarations[i] = format!("{path}-{}", offset + 1);
            }
        }
    }
}

impl TsLexical {
    pub(crate) fn selected(&self, name: &str, at: Point) -> Option<usize> {
        let mut scope = self
            .scopes
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| s.start <= at && at < s.end)
            .map(|(i, _)| i)?;
        let mut selected = None;
        loop {
            let frame = self.scopes.get(scope)?;
            if frame.uncertain {
                return None;
            }
            if selected.is_none() {
                selected = self
                    .bindings
                    .iter()
                    .enumerate()
                    .find(|(_, b)| b.scope == scope && b.name == name)
                    .map(|(i, _)| i);
            }
            match frame.parent {
                Some(parent) => scope = parent,
                None => return selected,
            }
        }
    }
}

pub(super) fn collect(
    program: Node,
    src: &[u8],
    defs: &mut Vec<TsFragmentDef>,
    imports: &[TsImport],
    iife_bodies: &HashSet<usize>,
) -> TsLexical {
    let legacy = defs.len();
    let facts = TsLexical {
        scopes: Vec::new(),
        bindings: Vec::new(),
        declarations: defs.iter().map(|d| d.name.clone()).collect(),
        reference_bindings: Vec::new(),
    };
    let mut c = Collector {
        src,
        defs,
        facts,
        legacy,
        iife_bodies,
        iife_scopes: HashSet::new(),
        opaque_scopes: HashSet::new(),
    };
    c.frame(program, None, true);
    for import in imports {
        for binding in &import.bindings {
            c.bind(
                0,
                binding.local.clone(),
                TsLexicalTarget::Import(binding.local.clone()),
            );
        }
    }
    c.visit(program, 0, "");
    block_type_imports(&mut c, program);
    allocate_paths(&mut c.facts, legacy);
    c.facts
}

pub(super) fn select_references(facts: &mut TsLexical, refs: &mut Vec<TsRef>) {
    refs.retain(|r| {
        r.at.and_then(|at| facts.selected(&r.name, at))
            .is_some_and(|i| {
                let target = &facts.bindings[i].target;
                !matches!(target, TsLexicalTarget::Blocked)
                    && (r.member.is_none() || matches!(target, TsLexicalTarget::Import(_)))
            })
    });
    facts.reference_bindings = refs
        .iter()
        .map(|r| r.at.and_then(|at| facts.selected(&r.name, at)))
        .collect();
}

fn block_type_imports(c: &mut Collector<'_>, program: Node) {
    for stmt in children(program)
        .into_iter()
        .filter(|n| n.kind() == "import_statement")
    {
        let whole = has_type_keyword(stmt);
        for clause in children(stmt)
            .into_iter()
            .filter(|n| n.kind() == "import_clause")
        {
            for child in children(clause) {
                if whole {
                    let names = match child.kind() {
                        "identifier" => vec![text(child, c.src)],
                        "namespace_import" => children(child)
                            .into_iter()
                            .filter(|n| n.kind() == "identifier")
                            .map(|n| text(n, c.src))
                            .collect(),
                        _ => Vec::new(),
                    };
                    for name in names {
                        c.bind(0, name, TsLexicalTarget::Blocked);
                    }
                }
                if child.kind() != "named_imports" {
                    continue;
                }
                for spec in children(child) {
                    if whole || has_type_keyword(spec) {
                        if let Some(name) = spec
                            .child_by_field_name("alias")
                            .or_else(|| spec.child_by_field_name("name"))
                        {
                            c.bind(0, text(name, c.src), TsLexicalTarget::Blocked);
                        }
                    }
                }
            }
        }
    }
}

fn has_type_keyword(node: Node) -> bool {
    (0..node.child_count())
        .filter_map(|i| node.child(i))
        .any(|n| n.kind() == "type")
}
