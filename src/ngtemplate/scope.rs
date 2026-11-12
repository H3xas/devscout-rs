// Declarations belong to views rather than HTML elements. Collecting the full
// view graph before lookup preserves forward references and declaration identity.
// Structural expressions and explicit-template host bindings use the containing
// view; new locals belong to the embedded view's bindings and body.

use super::entities::Context::{self, AttributeExpression, Interpolation};
use super::expr::{parse_action, parse_binding, Read};
use super::markup::{interpolations, Attr, Event};
use super::micro::parse_micro;
use super::syntax::{Entity, Expression, Span};
use super::{GapReason, TemplateGap, TemplateRead, TemplateScan};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Default)]
struct View {
    parent: Option<usize>,
    declarations: HashMap<String, Entity>,
    refused: bool,
}

struct Site {
    view: usize,
    reads: Result<Vec<Read>, ()>,
    expression: Expression,
    event: bool,
    project: bool,
}

#[derive(Serialize)]
pub(super) struct Occurrence {
    name: String,
    start: usize,
    end: usize,
    line: usize,
    kind: &'static str,
    receiver: &'static str,
    event: bool,
    keyed: bool,
    target: Option<Entity>,
    classification: &'static str,
}

#[derive(Serialize)]
pub(super) struct Refusal {
    reason: &'static str,
    span: Span,
    line: usize,
}

#[derive(Serialize, Default)]
pub(super) struct Analysis {
    pub(super) scan: TemplateScan,
    pub(super) occurrences: Vec<Occurrence>,
    pub(super) refusals: Vec<Refusal>,
}

struct Html {
    tag: String,
    parent: usize,
    block_depth: usize,
    refusal: Option<usize>,
}

struct BlockFrame {
    kind: String,
    parent: usize,
    html_depth: usize,
}

struct Collector {
    views: Vec<View>,
    current: usize,
    sites: Vec<Site>,
    html: Vec<Html>,
    blocks: Vec<BlockFrame>,
    previous: Option<(String, usize)>,
    out: Analysis,
    length: usize,
    first_line: usize,
    uncertain: Option<&'static str>,
}

impl Collector {
    fn child(&mut self) -> usize {
        let id = self.views.len();
        self.views.push(View {
            parent: Some(self.current),
            refused: self.views[self.current].refused,
            ..View::default()
        });
        id
    }

    fn declare(&mut self, entity: Entity) {
        self.views[self.current]
            .declarations
            .entry(entity.name.clone())
            .or_insert(entity);
    }

    fn site(&mut self, expression: Expression, event: bool, context: Context) {
        if self.views[self.current].refused {
            return;
        }
        let reads = if event {
            parse_action(&expression.text, expression.line, context)
        } else {
            parse_binding(&expression.text, expression.line, context)
        };
        if reads.is_err() && malformed_ending(&expression.text, expression.line, context) {
            self.uncertain = Some("malformed-expression-tail");
        }
        self.sites.push(Site {
            view: self.current,
            reads,
            expression,
            event,
            project: true,
        });
    }

    fn gap(&mut self, expression: &Expression, reason: &'static str) {
        self.out.scan.gaps.push(TemplateGap {
            line: expression.line,
            reason: GapReason::UnparsedExpression,
        });
        self.out.refusals.push(Refusal {
            reason,
            span: Span {
                start: expression.start,
                end: expression.start + expression.text.len(),
            },
            line: expression.line,
        });
    }

    fn open(
        &mut self,
        tag: String,
        attrs: &[Attr],
        closes: bool,
        start: usize,
        end: usize,
    ) -> Result<(), ()> {
        let parent = self.current;
        let refusal = self.structural(attrs, closes, start, end)?;
        for attr in attrs
            .iter()
            .filter(|a| a.name.starts_with('#') || a.name.starts_with("ref-"))
        {
            let name = attr
                .name
                .strip_prefix('#')
                .or_else(|| attr.name.strip_prefix("ref-"))
                .ok_or(())?;
            if !super::syntax::identifier(name) {
                return Err(());
            }
            self.declare(Entity {
                kind: "Reference",
                name: name.to_string(),
                span: attr.span,
            });
        }
        for attr in attrs {
            self.attribute(&tag, attr);
        }
        if tag.eq_ignore_ascii_case("ng-template") || tag.eq_ignore_ascii_case("ng-content") {
            self.current = self.child();
            for attr in attrs.iter().filter(|a| a.name.starts_with("let-")) {
                let name = &attr.name[4..];
                if !super::syntax::identifier(name) {
                    return Err(());
                }
                self.declare(Entity {
                    kind: "Variable",
                    name: name.to_string(),
                    span: attr.span,
                });
            }
        }
        if closes {
            self.current = parent;
        } else {
            self.html.push(Html {
                tag,
                parent,
                block_depth: self.blocks.len(),
                refusal,
            });
        }
        Ok(())
    }

    fn structural(
        &mut self,
        attrs: &[Attr],
        closes: bool,
        start: usize,
        end: usize,
    ) -> Result<Option<usize>, ()> {
        let mut refusal = None;
        let parent = self.current;
        let structural: Vec<_> = attrs.iter().filter(|a| a.name.starts_with('*')).collect();
        if structural.len() > 1 {
            return Err(());
        }
        if let Some(attr) = structural.first() {
            let (text, line) = attr.value.clone().unwrap_or((String::new(), attr.line));
            let expression = Expression::at(&text, attr.value_start, line);
            let micro = parse_micro(&text, line, AttributeExpression);
            self.current = self.child();
            match micro {
                Ok(micro) => {
                    self.sites.push(Site {
                        view: parent,
                        reads: Ok(micro.reads),
                        expression,
                        event: false,
                        project: true,
                    });
                    for local in micro.locals {
                        self.declare(Entity {
                            kind: "Variable",
                            name: local.name,
                            span: Span {
                                start: if local.from_directive {
                                    attr.span.start + 1
                                } else {
                                    attr.value_start + local.span.start
                                },
                                end: attr.value_start + local.span.end,
                            },
                        });
                    }
                }
                Err(()) => {
                    self.views[self.current].refused = true;
                    refusal = Some(self.out.refusals.len());
                    self.gap(&expression, "structural-microsyntax");
                    let region = self
                        .out
                        .refusals
                        .last_mut()
                        .expect("the refusal was just appended");
                    region.span = Span {
                        start,
                        end: if closes { end } else { self.length },
                    };
                }
            }
        }
        Ok(refusal)
    }

    fn attribute(&mut self, tag: &str, attr: &Attr) {
        if self.views[self.current].refused {
            return;
        }
        let name = attr.name.as_str();
        if name.starts_with('*')
            || name.starts_with('#')
            || name.starts_with("ref-")
            || (name.starts_with("let-") && tag.eq_ignore_ascii_case("ng-template"))
        {
            return;
        }
        let (text, line) = attr.value.clone().unwrap_or((String::new(), attr.line));
        let expression = Expression::at(&text, attr.value_start, line);
        if !valid_binding_name(name) {
            self.gap(&expression, "binding-name");
            return;
        }
        if name.starts_with('(') || name.starts_with("on-") {
            self.site(expression, true, AttributeExpression);
        } else if name.starts_with('[') || name.starts_with("bind-") || name.starts_with("bindon-")
        {
            let two_way = name.starts_with("[(") || name.starts_with("bindon-");
            self.site(expression.clone(), false, AttributeExpression);
            if two_way {
                self.site(expression, true, AttributeExpression);
                self.sites
                    .last_mut()
                    .expect("the event site was just appended")
                    .project = false;
            }
        } else {
            for piece in interpolations(&text, line) {
                match piece {
                    Ok(mut value) => {
                        value.start += attr.value_start;
                        self.site(value, false, Interpolation);
                    }
                    Err(mut damaged) => {
                        if damaged.start + damaged.text.len() == text.len() {
                            self.uncertain = Some("ambiguous-attribute-interpolation");
                        }
                        damaged.start += attr.value_start;
                        self.gap(&damaged, "attribute-interpolation");
                    }
                }
            }
        }
    }

    fn close(&mut self, tag: &str, end: usize) -> Result<(), ()> {
        let open = self.html.pop().ok_or(())?;
        if !open.tag.eq_ignore_ascii_case(tag) || open.block_depth != self.blocks.len() {
            return Err(());
        }
        if let Some(index) = open.refusal {
            self.out.refusals[index].span.end = end;
        }
        self.current = open.parent;
        Ok(())
    }

    fn block(&mut self, block: super::syntax::Block) -> Result<(), ()> {
        if self.blocks.len() + self.html.len() > 128 {
            return Err(());
        }
        let previous = self.previous.take();
        let valid_previous = |kinds: &[&str]| {
            previous
                .as_ref()
                .is_some_and(|(kind, view)| *view == self.current && kinds.contains(&kind.as_str()))
        };
        match block.kind.as_str() {
            "else" | "else if" if !valid_previous(&["if", "else if"]) => return Err(()),
            "empty" if !valid_previous(&["for"]) => return Err(()),
            "placeholder" | "loading" | "error"
                if !valid_previous(&["defer", "placeholder", "loading"]) =>
            {
                return Err(())
            }
            "case" | "default" if self.blocks.last().is_none_or(|b| b.kind != "switch") => {
                return Err(())
            }
            _ => {}
        }
        let parent = self.current;
        let outer = if matches!(block.kind.as_str(), "case" | "default") {
            self.blocks.last().ok_or(())?.parent
        } else {
            parent
        };
        self.current = outer;
        for expression in block.outer {
            self.site(expression, false, Interpolation);
        }
        self.current = parent;
        self.current = self.child();
        for declaration in block.declarations {
            self.declare(declaration);
        }
        for expression in block.inner {
            self.site(expression, false, Interpolation);
        }
        self.blocks.push(BlockFrame {
            kind: block.kind,
            parent,
            html_depth: self.html.len(),
        });
        Ok(())
    }

    fn end_block(&mut self) -> Result<(), ()> {
        let block = self.blocks.pop().ok_or(())?;
        if block.html_depth != self.html.len() {
            return Err(());
        }
        self.current = block.parent;
        self.previous = Some((block.kind, block.parent));
        Ok(())
    }

    fn event(&mut self, event: Event) -> Result<(), &'static str> {
        if matches!(
            &event,
            Event::Open { .. }
                | Event::Close { .. }
                | Event::Interp { .. }
                | Event::Let { .. }
                | Event::Boundary
        ) {
            self.previous = None;
        }
        match event {
            Event::Boundary => {}
            Event::Refused(expression) => self.gap(&expression, "interpolation-boundary"),
            Event::Open {
                tag,
                attrs,
                closes,
                start,
                end,
            } => self
                .open(tag, &attrs, closes, start, end)
                .map_err(|()| "invalid-element-declarations")?,
            Event::Close { tag, end } => self
                .close(&tag, end)
                .map_err(|()| "crossed-or-unmatched-html-boundary")?,
            Event::Interp { expr, line, start } => {
                self.site(Expression::at(&expr, start, line), false, Interpolation)
            }
            Event::Let {
                declaration,
                initializer,
            } => {
                self.require_expression(&initializer, "unparsed-let-initializer")?;
                self.declare(declaration);
                self.site(initializer, false, Interpolation);
            }
            Event::Block(block) => {
                for expression in block.outer.iter().chain(&block.inner) {
                    self.require_expression(expression, "unparsed-block-expression")?;
                }
                self.block(block)
                    .map_err(|()| "unassociated-or-excessive-view-boundary")?;
            }
            Event::EndBlock => self
                .end_block()
                .map_err(|()| "crossed-or-unmatched-block-boundary")?,
            Event::Invalid { line, reason } => {
                self.first_line = line;
                return Err(reason);
            }
            Event::Gap { line, reason } => self.out.scan.gaps.push(TemplateGap { line, reason }),
        }
        Ok(())
    }

    fn require_expression(
        &mut self,
        expression: &Expression,
        reason: &'static str,
    ) -> Result<(), &'static str> {
        if !self.views[self.current].refused
            && parse_binding(&expression.text, expression.line, Interpolation).is_err()
        {
            self.first_line = expression.line;
            Err(reason)
        } else {
            Ok(())
        }
    }

    fn lookup(&self, mut view: usize, name: &str) -> Option<Entity> {
        loop {
            if let Some(entity) = self.views[view].declarations.get(name) {
                return Some(entity.clone());
            }
            view = self.views[view].parent?;
        }
    }

    fn bind(&mut self, site: Site) {
        if self.views[site.view].refused {
            return;
        }
        let Ok(reads) = site.reads else {
            self.gap(&site.expression, "expression-grammar");
            return;
        };
        for read in reads {
            let target = (!read.keyed_this && !read.nested)
                .then(|| self.lookup(site.view, &read.name))
                .flatten()
                .filter(|entity| !read.explicit_this || entity.kind != "LetDeclaration");
            let event = site.event && read.name == "$event" && !read.nested;
            let classification = if read.nested {
                "nested"
            } else if target.is_some() {
                "entity"
            } else if event {
                "event"
            } else {
                "component"
            };
            if classification == "component" && site.project {
                self.out.scan.reads.push(TemplateRead {
                    name: read.name.clone(),
                    line: read.line,
                });
            }
            self.out.occurrences.push(Occurrence {
                name: read.name,
                start: site.expression.start + read.start,
                end: site.expression.start + read.end,
                line: read.line,
                kind: read.kind,
                receiver: if read.nested {
                    "Nested"
                } else if read.explicit_this {
                    "ThisReceiver"
                } else {
                    "ImplicitReceiver"
                },
                event: site.event,
                keyed: read.keyed_this,
                target,
                classification,
            });
        }
    }

    fn refuse(mut self, reason: &'static str) -> Analysis {
        self.out = Analysis::default();
        self.gap(
            &Expression::at(&" ".repeat(self.length), 0, self.first_line),
            reason,
        );
        self.out
    }
}

pub(super) fn analyze(text: &str, first_line: usize) -> Analysis {
    let mut collector = Collector {
        views: vec![View::default()],
        current: 0,
        sites: Vec::new(),
        html: Vec::new(),
        blocks: Vec::new(),
        previous: None,
        out: Analysis::default(),
        length: text.len(),
        first_line,
        uncertain: None,
    };
    for event in super::markup::events(text, first_line) {
        if let Err(reason) = collector.event(event) {
            return collector.refuse(reason);
        }
    }
    if !collector.blocks.is_empty() {
        return collector.refuse("unclosed-block-view");
    }
    if let Some(reason) = collector.uncertain {
        return collector.refuse(reason);
    }
    for site in std::mem::take(&mut collector.sites) {
        collector.bind(site);
    }
    collector.out
}

fn malformed_ending(text: &str, line: usize, context: Context) -> bool {
    super::expr::lex(text, line, context)
        .ok()
        .and_then(|tokens| tokens.last().cloned())
        .is_some_and(|token| {
            matches!(
                token.tok,
                super::expr::Tok::Punct(
                    "+" | "-" | "*" | "/" | "%" | "&&" | "||" | "??" | "=" | "?" | ":" | "|"
                )
            )
        })
}

fn valid_binding_name(name: &str) -> bool {
    if name.starts_with("[(") {
        return name.ends_with(")]") && name.len() > 4;
    }
    if name.starts_with('[') {
        return name.ends_with(']') && name.len() > 2;
    }
    if name.starts_with('(') {
        return name.ends_with(')') && name.len() > 2;
    }
    for prefix in ["bind-", "bindon-", "on-"] {
        if name.starts_with(prefix) {
            return name.len() > prefix.len();
        }
    }
    true
}

impl Analysis {
    pub(super) fn remap(&mut self, origin: &super::origin::Inline) {
        for read in &mut self.scan.reads {
            read.line = origin.line(read.line);
        }
        for gap in &mut self.scan.gaps {
            gap.line = origin.line(gap.line);
        }
        for occurrence in &mut self.occurrences {
            occurrence.start = origin.offset(occurrence.start);
            occurrence.end = origin.offset(occurrence.end);
            occurrence.line = origin.line(occurrence.line);
            if let Some(target) = &mut occurrence.target {
                origin.span(&mut target.span);
            }
        }
        for refusal in &mut self.refusals {
            origin.span(&mut refusal.span);
            refusal.line = origin.line(refusal.line);
        }
    }
}
