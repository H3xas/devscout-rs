//! Unknown values remain distinct from absent implicit-usings assignments.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(super) struct Properties {
    values: BTreeMap<String, Option<String>>,
}

impl Properties {
    pub(super) fn new() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
    pub(super) fn assign(&mut self, name: &str, value: Option<String>) {
        self.values.insert(name.to_ascii_lowercase(), value);
    }
    pub(super) fn get(&self, name: &str) -> Option<String> {
        let key = name.to_ascii_lowercase();
        if key == "implicitusings" && !self.values.contains_key(&key) {
            return Some(String::new());
        }
        self.values.get(&key).cloned().flatten()
    }
    pub(super) fn was_assigned(&self, name: &str) -> bool {
        self.values.contains_key(&name.to_ascii_lowercase())
    }
    pub(super) fn implicit(&self) -> super::Result<Option<String>> {
        match self.values.get("implicitusings") {
            None => Ok(None),
            Some(Some(value)) => Ok(Some(value.clone())),
            Some(None) => Err(()),
        }
    }
    pub(super) fn set_reserved_project(&mut self, project: &str, root: &Path) {
        let full = root.join(project);
        let dir = full.parent().unwrap_or(root).to_string_lossy().into_owned();
        self.assign("MSBuildProjectDirectory", Some(dir.clone()));
        self.assign(
            "MSBuildProjectFullPath",
            Some(full.to_string_lossy().into_owned()),
        );
        self.assign(
            "MSBuildProjectName",
            Some(
                full.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ),
        );
        self.assign("MSBuildProjectExtension", Some(".csproj".into()));
    }
}

pub(super) fn relevant<'a>(
    documents: impl Iterator<Item = &'a [super::Declaration]>,
    sdk_needed: bool,
) -> BTreeSet<String> {
    let mut graph = BTreeMap::<String, BTreeSet<String>>::new();
    let mut needed: BTreeSet<String> = [
        "implicitusings",
        "directorybuildpropspath",
        "directorybuildtargetspath",
        "importdirectorybuildprops",
        "importdirectorybuildtargets",
        "custombeforemicrosoftcommonprops",
        "customaftermicrosoftcommonprops",
        "custombeforemicrosoftcommontargets",
        "customaftermicrosoftcommontargets",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    if sdk_needed {
        needed.extend(
            [
                "targetframework",
                "targetframeworkidentifier",
                "targetframeworkversion",
            ]
            .into_iter()
            .map(str::to_string),
        );
    }
    for document in documents {
        dependency_graph(document, &BTreeSet::new(), &mut graph, &mut needed);
    }
    let mut pending: Vec<_> = needed.iter().cloned().collect();
    while let Some(name) = pending.pop() {
        if let Some(dependencies) = graph.get(&name) {
            for dependency in dependencies {
                if needed.insert(dependency.clone()) {
                    pending.push(dependency.clone());
                }
            }
        }
    }
    needed
}

fn references(text: &str) -> BTreeSet<String> {
    let mut needed = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("$(") {
        rest = &rest[at + 2..];
        if let Some(end) = rest.find(')') {
            let name = &rest[..end];
            if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                needed.insert(name.to_ascii_lowercase());
            }
        }
    }
    needed
}

fn dependency_graph(
    declarations: &[super::Declaration],
    inherited: &BTreeSet<String>,
    graph: &mut BTreeMap<String, BTreeSet<String>>,
    needed: &mut BTreeSet<String>,
) {
    use super::Declaration;
    for declaration in declarations {
        match declaration {
            Declaration::Group {
                conditions,
                declarations,
            } => {
                let mut dependencies = inherited.clone();
                dependencies.extend(
                    conditions
                        .iter()
                        .flat_map(|condition| references(condition)),
                );
                dependency_graph(declarations, &dependencies, graph, needed);
            }
            Declaration::Property {
                name,
                value,
                conditions,
                ..
            } => {
                let dependencies = graph.entry(name.to_ascii_lowercase()).or_default();
                dependencies.extend(inherited.clone());
                dependencies.extend(references(value));
                dependencies.extend(
                    conditions
                        .iter()
                        .flat_map(|condition| references(condition)),
                );
            }
            Declaration::Using(item) => {
                needed.extend(inherited.clone());
                needed.extend(
                    item.conditions
                        .iter()
                        .flat_map(|condition| references(condition)),
                );
                needed.extend(
                    item.attributes
                        .iter()
                        .flat_map(|(_, value)| references(value)),
                );
            }
            Declaration::Import {
                path, conditions, ..
            } => {
                needed.extend(inherited.clone());
                needed.extend(references(path));
                needed.extend(
                    conditions
                        .iter()
                        .flat_map(|condition| references(condition)),
                );
            }
            Declaration::Refuse => {}
        }
    }
}
