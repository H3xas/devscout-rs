//! XML is decoded once; comments never become declarations.

use super::Result;
use roxmltree::{Document, Node, ParsingOptions};

#[derive(Clone)]
pub(super) enum Declaration {
    Group {
        conditions: Vec<String>,
        declarations: Vec<Declaration>,
    },
    Property {
        name: String,
        value: String,
        conditions: Vec<String>,
        valid: bool,
    },
    Using(Using),
    Import {
        path: String,
        conditions: Vec<String>,
        valid: bool,
    },
    Refuse,
}

#[derive(Clone)]
pub(super) struct Using {
    pub attributes: Vec<(String, String)>,
    pub conditions: Vec<String>,
    pub valid: bool,
}

fn document(bytes: &[u8]) -> Result<Document<'_>> {
    if bytes.len() > 1024 * 1024 {
        return Err(());
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ())?
        .trim_start_matches('\u{feff}');
    if has_doctype(text) {
        return Err(());
    }
    let doc = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 65536,
            ..ParsingOptions::default()
        },
    )
    .map_err(|_| ())?;
    let root = doc.root_element();
    if root.tag_name().name() != "Project" || !namespace(root) {
        return Err(());
    }
    Ok(doc)
}

#[derive(Clone)]
pub(super) struct Parsed {
    pub sdk: Option<String>,
    pub declarations: Vec<Declaration>,
}

pub(super) fn parse(bytes: &[u8]) -> Result<Parsed> {
    let doc = document(bytes)?;
    let mut declarations = Vec::new();
    walk(doc.root_element(), &[], &mut declarations, 0)?;
    Ok(Parsed {
        sdk: doc.root_element().attribute("Sdk").map(str::to_string),
        declarations,
    })
}

fn namespace(node: Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().namespace(),
        None | Some("http://schemas.microsoft.com/developer/msbuild/2003")
    )
}

fn conditions(node: Node<'_, '_>, inherited: &[String]) -> Vec<String> {
    let mut out = inherited.to_vec();
    if matches!(
        node.tag_name().name(),
        "PropertyGroup" | "ItemGroup" | "ImportGroup"
    ) && !node
        .attributes()
        .all(|a| a.namespace().is_none() && matches!(a.name(), "Condition" | "Label"))
    {
        out.push("unsupported".into());
    }
    if let Some(condition) = node.attribute("Condition") {
        out.push(condition.into());
    }
    out
}

fn walk(
    node: Node<'_, '_>,
    guards: &[String],
    out: &mut Vec<Declaration>,
    depth: usize,
) -> Result<()> {
    if depth > 64 {
        return Err(());
    }
    for child in node.children().filter(Node::is_element) {
        let guards = conditions(child, guards);
        if node.tag_name().name() == "PropertyGroup"
            && child.children().any(|node| node.is_element())
        {
            unknown(child, out);
            continue;
        }
        match child.tag_name().name() {
            "PropertyGroup" | "ImportGroup"
                if namespace(child) && node.tag_name().name() == "Project" =>
            {
                let mut declarations = Vec::new();
                walk(child, &[], &mut declarations, depth + 1)?;
                out.push(Declaration::Group {
                    conditions: guards,
                    declarations,
                });
            }
            "ItemGroup" if namespace(child) && node.tag_name().name() == "Project" => {
                walk(child, &guards, out, depth + 1)?
            }
            "Import" if matches!(node.tag_name().name(), "Project" | "ImportGroup") => {
                out.push(Declaration::Import {
                    path: child.attribute("Project").unwrap_or("").into(),
                    conditions: guards,
                    valid: namespace(child)
                        && child.attributes().all(|a| a.namespace().is_none())
                        && child
                            .attributes()
                            .all(|a| matches!(a.name(), "Project" | "Condition" | "Label"))
                        && !child.children().any(|n| n.is_element()),
                })
            }
            "Using" if node.tag_name().name() == "ItemGroup" => {
                out.push(Declaration::Using(Using {
                    attributes: child
                        .attributes()
                        .filter(|a| a.name() != "Condition")
                        .map(|a| (a.name().into(), a.value().into()))
                        .collect(),
                    conditions: guards,
                    valid: namespace(child)
                        && child.attributes().all(|a| a.namespace().is_none())
                        && !child.children().any(|n| n.is_element()),
                }))
            }
            _ if node.tag_name().name() == "PropertyGroup" => out.push(Declaration::Property {
                name: child.tag_name().name().into(),
                value: child
                    .children()
                    .filter(Node::is_text)
                    .filter_map(|n| n.text())
                    .collect::<String>(),
                conditions: guards,
                valid: namespace(child)
                    && child.attributes().all(|a| a.namespace().is_none())
                    && !child.children().any(|n| n.is_element())
                    && child
                        .attributes()
                        .all(|a| matches!(a.name(), "Condition" | "Label")),
            }),
            _ if node.tag_name().name() == "ItemGroup" || child.tag_name().name() == "Target" => {}
            _ => unknown(child, out),
        }
    }
    Ok(())
}

fn unknown(node: Node<'_, '_>, out: &mut Vec<Declaration>) {
    for child in node.descendants().filter(Node::is_element) {
        if matches!(child.tag_name().name(), "Using" | "Import" | "Sdk") {
            out.push(Declaration::Refuse);
        }
        if child
            .parent()
            .is_some_and(|p| p.tag_name().name() == "PropertyGroup")
        {
            out.push(Declaration::Property {
                name: child.tag_name().name().into(),
                value: String::new(),
                conditions: Vec::new(),
                valid: false,
            });
        }
    }
}

fn has_doctype(mut text: &str) -> bool {
    while let Some(at) = text.find('<') {
        text = &text[at..];
        let end = if text.starts_with("<!--") {
            "-->"
        } else if text.starts_with("<![CDATA[") {
            "]]>"
        } else if text.starts_with("<!DOCTYPE") {
            return true;
        } else {
            ">"
        };
        let Some(at) = text.find(end) else {
            return false;
        };
        text = &text[at + end.len()..];
    }
    false
}
