//! Static, bounded evaluation of the project-wide namespace evidence path.

#[path = "usings/expressions.rs"]
mod expressions;
#[path = "usings/imports.rs"]
mod imports;
#[path = "usings/items.rs"]
mod items;
#[path = "usings/properties.rs"]
mod properties;
#[path = "usings/sdk.rs"]
pub(super) mod sdk;
#[path = "usings/xml.rs"]
mod xml;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use properties::Properties;
use xml::Declaration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    Bytes(Arc<[u8]>),
    Missing,
    Unreadable,
    Excluded,
}

pub(crate) trait Inputs {
    fn root(&self) -> &Path;
    fn read(&mut self, rel: &str) -> Read;
    fn begin_pass(&mut self) {}
    fn finish_pass(&mut self, _known: bool) {}
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UsingsEvidence {
    Known {
        implicit_usings: Option<String>,
        namespaces: Vec<String>,
    },
    NoEvidence,
}

impl UsingsEvidence {
    pub(crate) fn namespaces(self) -> Vec<String> {
        match self {
            Self::Known { namespaces, .. } => namespaces,
            Self::NoEvidence => Vec::new(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    documents: BTreeMap<String, Result<xml::Parsed>>,
}

impl Cache {
    pub(crate) fn evaluate(&mut self, project: &str, inputs: &mut impl Inputs) -> UsingsEvidence {
        inputs.begin_pass();
        let mut exploration = Evaluator::new(project, inputs, &mut self.documents, None);
        let _ = exploration.run();
        let reachable = exploration.visited.clone();
        let sdk_needed = exploration.properties.implicit().map_or(true, |value| {
            value
                .is_some_and(|v| v.eq_ignore_ascii_case("enable") || v.eq_ignore_ascii_case("true"))
        });
        drop(exploration);
        let relevant = properties::relevant(
            reachable.iter().filter_map(|path| {
                self.documents
                    .get(path)
                    .and_then(|doc| doc.as_ref().ok())
                    .map(|doc| doc.declarations.as_slice())
            }),
            sdk_needed,
        );
        inputs.begin_pass();
        let result = Evaluator::new(project, inputs, &mut self.documents, Some(relevant)).run();
        inputs.finish_pass(result.is_ok());
        result.unwrap_or(UsingsEvidence::NoEvidence)
    }
}

#[cfg(test)]
pub(crate) fn evaluate(project: &str, inputs: &mut impl Inputs) -> UsingsEvidence {
    Cache::default().evaluate(project, inputs)
}

type Result<T> = std::result::Result<T, ()>;

struct Evaluator<'a, I> {
    project: &'a str,
    inputs: &'a mut I,
    properties: Properties,
    active: Vec<String>,
    visited: BTreeSet<String>,
    reads: BTreeMap<String, Read>,
    documents: &'a mut BTreeMap<String, Result<xml::Parsed>>,
    items: Vec<items::Operation>,
    bytes: usize,
    occurrences: usize,
    relevant: Option<BTreeSet<String>>,
}

impl<'a, I: Inputs> Evaluator<'a, I> {
    fn new(
        project: &'a str,
        inputs: &'a mut I,
        documents: &'a mut BTreeMap<String, Result<xml::Parsed>>,
        relevant: Option<BTreeSet<String>>,
    ) -> Self {
        Self {
            project,
            inputs,
            properties: Properties::new(),
            active: Vec::new(),
            visited: BTreeSet::new(),
            reads: BTreeMap::new(),
            documents,
            items: Vec::new(),
            bytes: 0,
            occurrences: 0,
            relevant,
        }
    }

    fn run(&mut self) -> Result<UsingsEvidence> {
        let project = self.document(self.project)?;
        let sdk = project.sdk.clone().ok_or(())?;
        if !sdk::supported(&sdk) {
            return Err(());
        }
        self.properties
            .set_reserved_project(self.project, self.inputs.root());
        self.active.push(self.project.into());
        self.visited.insert(self.project.into());
        if let Some(props) = self.nearest(self.project, "Directory.Build.props")? {
            self.visit(&props)?;
        }
        self.items.push(items::Operation::Sdk(sdk));
        self.visit_declarations(self.project, &project.declarations)?;
        self.infer_framework();
        let controls = ["directorybuildtargetspath", "importdirectorybuildtargets"];
        if controls
            .iter()
            .any(|name| self.properties.was_assigned(name))
        {
            return Err(());
        }
        if let Some(targets) = self.nearest(self.project, "Directory.Build.targets")? {
            self.visit(&targets)?;
        }
        // Default-import controls can change the model even when no Using names them.
        for name in [
            "directorybuildpropspath",
            "importdirectorybuildprops",
            "custombeforemicrosoftcommonprops",
            "customaftermicrosoftcommonprops",
            "custombeforemicrosoftcommontargets",
            "customaftermicrosoftcommontargets",
        ] {
            if self.properties.was_assigned(name) {
                return Err(());
            }
        }
        self.properties.assign("Language", Some("C#".into()));
        let implicit_usings = self.properties.implicit()?;
        let operations = std::mem::take(&mut self.items);
        let namespaces = self.reduce(operations, implicit_usings.as_deref())?;
        Ok(UsingsEvidence::Known {
            implicit_usings,
            namespaces,
        })
    }

    fn read(&mut self, rel: &str) -> Result<Read> {
        if let Some(read) = self.reads.get(rel) {
            return Ok(read.clone());
        }
        if self.reads.len() >= 2048 {
            return Err(());
        }
        let read = self.inputs.read(rel);
        if let Read::Bytes(bytes) = &read {
            self.bytes = self.bytes.checked_add(bytes.len()).ok_or(())?;
            if self.bytes > 16 * 1024 * 1024 {
                return Err(());
            }
        }
        self.reads.insert(rel.into(), read.clone());
        Ok(read)
    }

    fn document(&mut self, rel: &str) -> Result<xml::Parsed> {
        let Read::Bytes(bytes) = self.read(rel)? else {
            return Err(());
        };
        let doc = self
            .documents
            .entry(rel.into())
            .or_insert_with(|| xml::parse(&bytes))
            .clone()?;
        if rel != self.project && doc.sdk.is_some() {
            return Err(());
        }
        Ok(doc)
    }

    fn visit(&mut self, rel: &str) -> Result<()> {
        self.occurrences += 1;
        if self.occurrences > 256 || self.active.len() >= 64 || self.active.iter().any(|p| p == rel)
        {
            return Err(());
        }
        if !self.visited.insert(rel.into()) {
            return Ok(());
        }
        let doc = self.document(rel)?;
        self.active.push(rel.into());
        let result = self.visit_declarations(rel, &doc.declarations);
        self.active.pop();
        result
    }

    fn property_relevant(&self, name: &str) -> bool {
        self.relevant
            .as_ref()
            .is_none_or(|relevant| relevant.contains(&name.to_ascii_lowercase()))
    }

    fn group_relevant(&self, declarations: &[Declaration]) -> bool {
        declarations.iter().any(|declaration| match declaration {
            Declaration::Property { name, .. } => self.property_relevant(name),
            Declaration::Group { declarations, .. } => self.group_relevant(declarations),
            _ => true,
        })
    }

    fn unknown_group(&mut self, file: &str, declarations: &[Declaration]) -> Result<()> {
        for declaration in declarations {
            match declaration {
                Declaration::Property { name, .. } => self.properties.assign(name, None),
                Declaration::Group { declarations, .. } => {
                    self.unknown_group(file, declarations)?
                }
                Declaration::Using(item) => {
                    let mut item = item.clone();
                    item.conditions.push("unsupported".into());
                    self.items.push(items::Operation::Using {
                        file: file.into(),
                        declaration: item,
                    });
                }
                _ => return Err(()),
            }
        }
        Ok(())
    }

    fn visit_declarations(&mut self, file: &str, doc: &[Declaration]) -> Result<()> {
        for declaration in doc {
            match declaration {
                Declaration::Group {
                    conditions,
                    declarations,
                } => {
                    if self.group_relevant(declarations) {
                        match self.guards(conditions, file) {
                            Some(true) => self.visit_declarations(file, declarations)?,
                            Some(false) => {}
                            None => self.unknown_group(file, declarations)?,
                        }
                    }
                }
                Declaration::Property {
                    name,
                    value,
                    conditions,
                    valid,
                } => {
                    if !self.property_relevant(name) {
                        continue;
                    }
                    let guard = self.guards(conditions, file);
                    if guard == Some(false) {
                        continue;
                    }
                    let value = if guard == Some(true) && *valid {
                        self.expand(value, file, 0).ok()
                    } else {
                        None
                    };
                    self.properties.assign(name, value);
                }
                Declaration::Using(operation) => self.items.push(items::Operation::Using {
                    file: file.into(),
                    declaration: operation.clone(),
                }),
                Declaration::Import {
                    path,
                    conditions,
                    valid,
                } => {
                    match self.guards(conditions, file) {
                        Some(false) => continue,
                        Some(true) if *valid => {}
                        _ => return Err(()),
                    }
                    let expanded = self.expand(path, file, 0)?;
                    let rel = self.path(parent(file), &expanded)?;
                    self.visit(&rel)?;
                }
                Declaration::Refuse => return Err(()),
            }
        }
        Ok(())
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}
