//! Contained path resolution and recorded upward-search dependencies.

use super::{parent, Evaluator, Inputs, Read, Result};
use std::path::{Component, Path, PathBuf};

impl<I: Inputs> Evaluator<'_, I> {
    pub(super) fn path(&self, base: &str, text: &str) -> Result<String> {
        if text.is_empty() || text.contains(['*', '?', ';', '%', '\0']) {
            return Err(());
        }
        let text = text.replace('\\', "/");
        let path = Path::new(&text);
        if text.as_bytes().get(1) == Some(&b':') && !path.is_absolute() {
            return Err(());
        }
        let joined = if path.is_absolute() {
            // The reserved directory properties expand to paths under the root,
            // so the root takes the same separators before the comparison.
            let root = self.inputs.root().to_string_lossy().replace('\\', "/");
            path.strip_prefix(&root).map_err(|_| ())?.to_path_buf()
        } else {
            Path::new(base).join(path)
        };
        let mut normalized = PathBuf::new();
        for component in joined.components() {
            match component {
                Component::Normal(name) => normalized.push(name),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !normalized.pop() {
                        return Err(());
                    }
                }
                _ => return Err(()),
            }
        }
        let rel = normalized.to_str().ok_or(())?.replace('\\', "/");
        if rel.is_empty() {
            return Err(());
        }
        Ok(rel)
    }

    pub(super) fn nearest(&mut self, file: &str, name: &str) -> Result<Option<String>> {
        self.search(parent(file), name)
    }

    fn search(&mut self, start: &str, name: &str) -> Result<Option<String>> {
        if name.is_empty() || name.contains(['/', '\\', '*', '?']) {
            return Err(());
        }
        let mut dir = start.to_string();
        loop {
            let candidate = if dir.is_empty() {
                name.into()
            } else {
                format!("{dir}/{name}")
            };
            match self.read(&candidate)? {
                Read::Bytes(_) => return Ok(Some(candidate)),
                Read::Missing => {}
                _ => return Err(()),
            }
            if dir.is_empty() {
                return Ok(None);
            }
            dir = parent(&dir).to_string();
        }
    }

    pub(super) fn function(
        &mut self,
        expression: &str,
        file: &str,
        depth: usize,
    ) -> Result<String> {
        let tail = expression.strip_prefix("[MSBuild]::").ok_or(())?;
        let (name, args) = tail.split_once('(').ok_or(())?;
        let args = args.strip_suffix(')').ok_or(())?;
        let args = arguments(args)?;
        let args = args
            .iter()
            .map(|arg| self.expand(arg, file, depth + 1))
            .collect::<Result<Vec<_>>>()?;
        let (name, start, directory) = match name {
            "GetPathOfFileAbove" if args.len() == 1 => {
                (args[0].as_str(), parent(file).to_string(), false)
            }
            "GetPathOfFileAbove" if args.len() == 2 => {
                (args[0].as_str(), self.search_start(file, &args[1])?, false)
            }
            "GetDirectoryNameOfFileAbove" if args.len() == 2 => {
                (args[1].as_str(), self.search_start(file, &args[0])?, true)
            }
            _ => return Err(()),
        };
        let Some(found) = self.search(&start, name)? else {
            return Ok(String::new());
        };
        let rel = if directory { parent(&found) } else { &found };
        Ok(self.inputs.root().join(rel).to_string_lossy().into_owned())
    }

    fn search_start(&self, file: &str, start: &str) -> Result<String> {
        let sentinel = format!("{}/__lookup__", start.trim_end_matches(['/', '\\']));
        let rel = self.path(parent(file), &sentinel)?;
        Ok(parent(&rel).into())
    }

    pub(super) fn exists(&mut self, value: &str) -> Result<bool> {
        let rel = self.path(parent(self.project), value)?;
        match self.read(&rel)? {
            Read::Bytes(_) => Ok(true),
            Read::Missing => Ok(false),
            _ => Err(()),
        }
    }
}

fn arguments(mut text: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    while !text.trim().is_empty() {
        text = text.trim_start();
        let quote = text.chars().next().ok_or(())?;
        if quote != '\'' && quote != '"' {
            return Err(());
        }
        text = &text[1..];
        let end = text.find(quote).ok_or(())?;
        out.push(text[..end].into());
        text = text[end + 1..].trim_start();
        if text.is_empty() {
            break;
        }
        text = text.strip_prefix(',').ok_or(())?;
        if text.trim().is_empty() {
            return Err(());
        }
    }
    Ok(out)
}
