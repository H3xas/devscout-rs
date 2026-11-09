//! Heading anchors: the slug a Markdown heading answers to, and the links from
//! the repository's tracked Markdown into the generated pages.
//!
//! A page that drops a heading its readers link to is a broken link in the
//! published documentation, so the check resolves every inbound link against
//! the headings the generated page actually carries.

#[path = "../test_process/mod.rs"]
mod test_process;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The GitHub-style slug of a heading: lowercase, spaces to hyphens, everything
/// that is neither alphanumeric nor a hyphen or underscore dropped.
pub fn slug(heading: &str) -> String {
    let mut slug = String::with_capacity(heading.len());
    for character in heading.trim().chars() {
        if character.is_alphanumeric() {
            slug.extend(character.to_lowercase());
        } else if character == '-' || character == '_' {
            slug.push(character);
        } else if character.is_whitespace() {
            slug.push('-');
        }
    }
    slug
}

/// A link from one tracked Markdown file into a generated page.
#[derive(Debug)]
pub struct InboundLink {
    pub from: PathBuf,
    pub target: String,
    pub anchor: String,
}

/// Every link from a tracked Markdown file to one of `pages`, by page file
/// name. `git ls-files` supplies the set, so a file the repository does not
/// track cannot make the check pass or fail.
pub fn inbound_links(root: &Path, pages: &[&str]) -> Result<Vec<InboundLink>, String> {
    let output = test_process::git_command()
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "*.md"])
        .output()
        .map_err(|error| format!("cannot run git ls-files: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed (exit {:?}): {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let listing = String::from_utf8(output.stdout)
        .map_err(|error| format!("git ls-files returned a non-UTF-8 path: {error}"))?;
    let mut links = Vec::new();
    for relative in listing.split('\0').filter(|path| !path.is_empty()) {
        let path = root.join(relative);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let directory = Path::new(relative).parent().unwrap_or(Path::new(""));
        for target in destinations(&text).map_err(|line| {
            format!(
                "{}:{line}: cannot read the destination of a link",
                path.display()
            )
        })? {
            let Some((file, fragment)) = target.split_once('#') else {
                continue;
            };
            let name = file.rsplit('/').next().unwrap_or(file).to_string();
            if !pages.contains(&name.as_str()) {
                continue;
            }
            let resolved = directory.join(file);
            if !resolved.exists() {
                return Err(format!(
                    "{} links {target}, which does not resolve next to it",
                    path.display()
                ));
            }
            links.push(InboundLink {
                from: PathBuf::from(relative),
                target: name,
                anchor: fragment.to_string(),
            });
        }
    }
    links.sort_by(|left, right| {
        (&left.target, &left.anchor, &left.from).cmp(&(&right.target, &right.anchor, &right.from))
    });
    Ok(links)
}

/// Every link target in `text`, from both link forms: an inline link whose
/// target carries a fragment, and every link reference definition, whether or
/// not a reference uses it. A line either form cannot be read on stops the
/// whole read with its line number, so no malformed link is skipped.
fn destinations(text: &str) -> Result<Vec<String>, usize> {
    let mut destinations = Vec::new();
    for (offset, line) in text.lines().enumerate() {
        match link_definition(line) {
            LinkDefinition::None => {}
            LinkDefinition::Unreadable => return Err(offset + 1),
            LinkDefinition::Destination(destination) if destination.starts_with("http") => {}
            LinkDefinition::Destination(destination) => destinations.push(destination.to_string()),
        }
    }
    destinations.extend(
        inline_destinations(text)?
            .into_iter()
            .map(|(_, destination)| destination),
    );
    Ok(destinations)
}

enum LinkDefinition<'a> {
    None,
    Unreadable,
    Destination(&'a str),
}

/// A definition line: a label in brackets, a colon, then a destination. The
/// label is not empty, holds no `]` and does not start with `^`, which marks a
/// footnote definition rather than a link. A line with a definition's shape but
/// an unreadable destination is `Unreadable`, never `None`.
fn link_definition(line: &str) -> LinkDefinition<'_> {
    let Some(rest) = strip_containers(line).strip_prefix('[') else {
        return LinkDefinition::None;
    };
    let Some(close) = rest.find(']') else {
        return LinkDefinition::None;
    };
    let label = &rest[..close];
    let Some(rest) = rest[close + 1..].strip_prefix(':') else {
        return LinkDefinition::None;
    };
    if label.is_empty() || label.starts_with('^') {
        return LinkDefinition::None;
    }
    match read_destination(rest) {
        Some(destination) => LinkDefinition::Destination(destination),
        None => LinkDefinition::Unreadable,
    }
}

/// The container prefixes a definition line may carry: leading whitespace,
/// block-quote markers and list markers, in any order and any number.
fn strip_containers(mut line: &str) -> &str {
    loop {
        let rest = line.trim_start();
        if let Some(rest) = rest.strip_prefix('>') {
            line = rest;
            continue;
        }
        if let Some(rest) = list_marker(rest) {
            line = rest;
            continue;
        }
        return rest;
    }
}

fn list_marker(line: &str) -> Option<&str> {
    match line.chars().next() {
        Some('-' | '*' | '+') => return line[1..].strip_prefix(' '),
        Some(character) if character.is_ascii_digit() => {}
        _ => return None,
    }
    let digits = line
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(line.len());
    let rest = line[digits..]
        .strip_prefix('.')
        .or_else(|| line[digits..].strip_prefix(')'))?;
    rest.strip_prefix(' ')
}

/// `[text](target)`: the destination of every inline link whose raw target
/// carries a fragment. An image and a target that already starts with `http`
/// are not page links. A value returned is the destination alone, without the
/// title and without the angle brackets.
fn inline_destinations(text: &str) -> Result<Vec<(usize, String)>, usize> {
    let mut links = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b']' || bytes.get(index + 1) != Some(&b'(') {
            index += 1;
            continue;
        }
        if index > 0 && bytes[index - 1] == b'!' {
            index += 1;
            continue;
        }
        let start = index + 2;
        let Some(close) = text[start..].find(')').map(|offset| start + offset) else {
            break;
        };
        let raw = text[start..close].trim();
        let line = text[..index].bytes().filter(|byte| *byte == b'\n').count() + 1;
        if raw.contains('#') && !raw.starts_with("http") {
            match read_destination(raw) {
                Some(destination) if destination.starts_with("http") => {}
                Some(destination) => links.push((line, destination.to_string())),
                None => return Err(line),
            }
        }
        index = close + 1;
    }
    Ok(links)
}

/// The destination of a link target in either link form: bare, a run of
/// non-whitespace, or in angle brackets, which hold no `<`, `>` or line break.
/// Either form may carry one title in double quotes, single quotes or
/// parentheses, on the same line, and nothing but whitespace may follow it.
fn read_destination(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let (destination, rest) = if let Some(inside) = text.strip_prefix('<') {
        let close = inside.find('>')?;
        (&inside[..close], &inside[close + 1..])
    } else {
        let end = text
            .find(|character: char| character.is_whitespace())
            .unwrap_or(text.len());
        (&text[..end], &text[end..])
    };
    if destination.is_empty()
        || destination
            .chars()
            .any(|character| matches!(character, '<' | '>' | '\n'))
    {
        return None;
    }
    if !only_a_title_follows(rest) {
        return None;
    }
    Some(destination)
}

fn only_a_title_follows(rest: &str) -> bool {
    let rest = rest.trim_start();
    if rest.is_empty() {
        return true;
    }
    let close = match rest.chars().next() {
        Some('"') => '"',
        Some('\'') => '\'',
        Some('(') => ')',
        _ => return false,
    };
    let body = &rest[1..];
    let Some(end) = body.find(close) else {
        return false;
    };
    body[end + close.len_utf8()..].trim().is_empty()
}

/// The slugs a page's headings answer to.
pub fn page_slugs(content: &str) -> BTreeMap<String, String> {
    let mut slugs = BTreeMap::new();
    for line in content.lines() {
        let heading = line
            .strip_prefix("### ")
            .or_else(|| line.strip_prefix("## "));
        if let Some(heading) = heading {
            let heading = heading.trim();
            slugs.insert(slug(heading), heading.to_string());
        }
    }
    slugs
}

/// The inbound links whose anchor no heading of the linked page answers to.
pub fn missing_anchors(pages: &[(&str, String)], links: &[InboundLink]) -> Vec<String> {
    let slugs: BTreeMap<&str, BTreeMap<String, String>> = pages
        .iter()
        .map(|(name, content)| (*name, page_slugs(content)))
        .collect();
    let mut missing = Vec::new();
    for link in links {
        let Some(page) = slugs.get(link.target.as_str()) else {
            missing.push(format!(
                "{} links {}, which is not one of the generated pages",
                link.from.display(),
                link.target
            ));
            continue;
        };
        if !page.contains_key(&link.anchor) {
            missing.push(format!(
                "{} links {}#{}, and no heading of that page answers to that anchor",
                link.from.display(),
                link.target,
                link.anchor
            ));
        }
    }
    missing
}
