//! Items use final properties while retaining expanded import order.

use super::{sdk::IMPLICIT_USINGS, xml::Using, Evaluator, Inputs, Result};

pub(super) enum Operation {
    Sdk(String),
    Using { file: String, declaration: Using },
}

impl<I: Inputs> Evaluator<'_, I> {
    pub(super) fn reduce(
        &mut self,
        operations: Vec<Operation>,
        implicit: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut namespaces = Vec::new();
        for operation in operations {
            match operation {
                Operation::Sdk(sdk) => self.sdk_namespaces(&sdk, implicit, &mut namespaces)?,
                Operation::Using { file, declaration } => {
                    self.item(&file, &declaration, &mut namespaces)?
                }
            }
        }
        namespaces.sort();
        namespaces.dedup();
        Ok(namespaces)
    }

    fn sdk_namespaces(
        &self,
        sdk: &str,
        implicit: Option<&str>,
        namespaces: &mut Vec<String>,
    ) -> Result<()> {
        if !implicit
            .is_some_and(|v| v.eq_ignore_ascii_case("enable") || v.eq_ignore_ascii_case("true"))
        {
            return Ok(());
        }
        let framework = self.properties.get("TargetFrameworkIdentifier").ok_or(())?;
        let (_, table) = IMPLICIT_USINGS
            .iter()
            .find(|(name, _)| *name == sdk)
            .ok_or(())?;
        namespaces.extend(
            table
                .iter()
                .filter(|name| {
                    **name != "System.Net.Http"
                        || !super::expressions::equal(&framework, ".NETFramework")
                })
                .map(|s| (*s).into()),
        );
        Ok(())
    }

    fn item(&mut self, file: &str, item: &Using, namespaces: &mut Vec<String>) -> Result<()> {
        match self.guards(&item.conditions, file) {
            Some(false) => return Ok(()),
            Some(true) => {}
            None => return Err(()),
        }
        if !item.valid
            || item.attributes.iter().any(|(name, value)| {
                matches!(name.as_str(), "Include" | "Remove") && value.is_empty()
            })
        {
            return Err(());
        }
        let mut include = None;
        let mut remove = None;
        let mut special = false;
        for (name, value) in &item.attributes {
            match name.as_str() {
                "Include" => include = Some(self.expand(value, file, 0)?),
                "Remove" => remove = Some(self.expand(value, file, 0)?),
                "Alias" | "Static" => special = true,
                "Label" => {}
                _ => return Err(()),
            }
        }
        match (include, remove) {
            (Some(value), None) => {
                let names = namespace_list(&value)?;
                if !special {
                    namespaces.extend(names);
                }
            }
            (None, Some(value)) if !special => {
                let names = namespace_list(&value)?;
                namespaces.retain(|n| !names.iter().any(|r| super::expressions::equal(n, r)));
            }
            _ => return Err(()),
        }
        Ok(())
    }
}

fn namespace_list(text: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for name in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        if !name.split('.').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
                && chars.all(|c| c.is_alphanumeric() || c == '_')
        }) {
            return Err(());
        }
        out.push(name.into());
    }
    Ok(out)
}
