use super::expr::{lex, Tok};
use super::*;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Corpus {
    schema_version: u32,
    angular_version: String,
    source: Source,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    package: String,
    tarball: String,
    tarball_sha256: String,
    compiler_sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    context: String,
    input: Input,
    angular: Angular,
    devscout: Expected,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    literal_source: String,
    expression: String,
    template: String,
    first_line: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Angular {
    status: String,
    literals: Vec<String>,
    errors: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Expected {
    status: String,
    reads: Vec<NamedLine>,
    gaps: Vec<Gap>,
    literal_tokens: Vec<Literal>,
}
#[derive(Deserialize)]
struct NamedLine {
    name: String,
    line: usize,
}
#[derive(Deserialize)]
struct Gap {
    line: usize,
    reason: String,
}
#[derive(Deserialize)]
struct Literal {
    content: Option<String>,
    line: usize,
}

fn corpus() -> Corpus {
    serde_json::from_str(include_str!(
        "../../fixtures/angular-templates/quoted-entity-contexts.json"
    ))
    .unwrap()
}

#[test]
fn angular_literal_entities_ac_1_matrix_contract() {
    let corpus = corpus();
    assert_eq!(corpus.schema_version, 1);
    assert_eq!(corpus.angular_version, "18.2.14");
    assert_eq!(corpus.source.package, "@angular/compiler");
    assert_eq!(
        corpus.source.tarball,
        "https://registry.npmjs.org/@angular/compiler/-/compiler-18.2.14.tgz"
    );
    assert_eq!(
        corpus.source.tarball_sha256,
        "febd99f2cbddba7563822e396b6e22d5567058e70c6642e0d7e366e3642c1b36"
    );
    assert_eq!(
        corpus.source.compiler_sha256,
        "32f42c775c15e3e99f63800c89c7ed3f72cac58019e7925625d32f0dc0fd756d"
    );
    assert_eq!(corpus.cases.len(), 40);
    let mut ids = HashSet::new();
    let mut cells = HashSet::new();
    let mut accepted = 0;
    for c in &corpus.cases {
        assert!(ids.insert(&c.id));
        assert!(cells.insert((c.input.literal_source.as_str(), c.context.as_str())));
        let s = &c.input.literal_source;
        let expression = match c.context.as_str() {
            "event" => format!("save('{s}', caption)"),
            "microsyntax" => format!("caption === '{s}'"),
            "property" | "text_interpolation" | "attribute_interpolation" => {
                format!("'{s}' + caption")
            }
            _ => panic!("unknown context"),
        };
        assert_eq!(c.input.expression, expression);
        let template = match c.context.as_str() {
            "property" => format!("<p [x]=\"{expression}\"></p>"),
            "event" => format!("<p (click)=\"{expression}\"></p>"),
            "microsyntax" => format!("<p *ngIf=\"{expression}\"></p>"),
            "text_interpolation" => format!("{{{{ {expression} }}}}"),
            _ => format!("<p title=\"{{{{ {expression} }}}}\"></p>"),
        };
        assert_eq!(c.input.template, template);
        assert_eq!(c.input.first_line, 1);
        match c.devscout.status.as_str() {
            "accepted" => {
                accepted += 1;
                assert_eq!(c.angular.status, "accepted");
                assert!(c.angular.errors.is_empty());
                assert!(c.devscout.gaps.is_empty());
                assert_eq!(c.devscout.literal_tokens.len(), 1);
                assert_eq!(
                    c.devscout.literal_tokens[0].content.as_ref(),
                    c.angular.literals.first()
                );
                let names: Vec<_> = c.devscout.reads.iter().map(|r| r.name.as_str()).collect();
                assert_eq!(
                    names,
                    if c.context == "event" {
                        vec!["save", "caption"]
                    } else {
                        vec!["caption"]
                    }
                );
            }
            "refused" => {
                assert_eq!(c.angular.status, "error");
                assert!(!c.angular.errors.is_empty());
                assert!(c.angular.literals.is_empty());
                assert!(c.devscout.reads.is_empty());
                assert!(c.devscout.literal_tokens.is_empty());
                assert_eq!(c.devscout.gaps.len(), 1);
            }
            _ => panic!("unknown status"),
        }
    }
    assert_eq!(accepted, 34);
    for s in [
        "a&b",
        "&amp",
        "&nbsp;",
        "&NotEqualTilde;",
        "&nosuchentity;",
        "&frac12;",
        "&#38",
        "&#38;",
    ] {
        for c in [
            "property",
            "event",
            "text_interpolation",
            "attribute_interpolation",
            "microsyntax",
        ] {
            assert!(cells.contains(&(s, c)));
        }
    }
}

#[test]
fn angular_literal_entities_ac_1_real_callers_and_literal_values() {
    for c in corpus().cases {
        let scan = scan_template(&c.input.template, c.input.first_line);
        let reads: Vec<_> = scan
            .reads
            .iter()
            .map(|r| (r.name.as_str(), r.line))
            .collect();
        let expected: Vec<_> = c
            .devscout
            .reads
            .iter()
            .map(|r| (r.name.as_str(), r.line))
            .collect();
        assert_eq!(reads, expected, "{}", c.id);
        let gaps: Vec<_> = scan
            .gaps
            .iter()
            .map(|g| {
                (
                    g.line,
                    if g.reason == GapReason::UnparsedExpression {
                        "unparsed-expression"
                    } else {
                        "unexpected"
                    },
                )
            })
            .collect();
        let expected: Vec<_> = c
            .devscout
            .gaps
            .iter()
            .map(|g| (g.line, g.reason.as_str()))
            .collect();
        assert_eq!(gaps, expected, "{}", c.id);
        let tokens = lex(
            &c.input.expression,
            c.input.first_line,
            if c.context.ends_with("interpolation") {
                super::entities::Context::Interpolation
            } else {
                super::entities::Context::AttributeExpression
            },
        );
        if c.devscout.status == "refused" {
            assert!(tokens.is_err(), "{}", c.id);
        } else {
            let literals: Vec<_> = tokens
                .unwrap()
                .into_iter()
                .filter_map(|t| match t.tok {
                    Tok::Str(content) => Some((content, t.line)),
                    _ => None,
                })
                .collect();
            let expected: Vec<_> = c
                .devscout
                .literal_tokens
                .into_iter()
                .map(|l| (l.content, l.line))
                .collect();
            assert_eq!(literals, expected, "{}", c.id);
        }
    }
}
