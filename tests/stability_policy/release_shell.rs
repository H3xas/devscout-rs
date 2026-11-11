#[derive(Clone, Copy, Debug, PartialEq)]
enum Quote {
    Bare,
    Single,
    Double,
}

#[derive(Debug)]
struct Word {
    text: String,
    single_dollar: bool,
    line: usize,
}

fn commands(script: &str) -> Result<Vec<Vec<Word>>, String> {
    if script
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err("run: control character".to_string());
    }
    let source = script.replace("\r\n", "\n");
    let mut chars = source.chars().peekable();
    let mut quote = Quote::Bare;
    let mut word = String::new();
    let mut active = false;
    let mut single_dollar = false;
    let mut start = 1;
    let mut line = 1;
    let mut command = Vec::new();
    let mut out = Vec::new();
    let finish = |command: &mut Vec<Word>,
                  word: &mut String,
                  active: &mut bool,
                  single: &mut bool,
                  start| {
        if *active {
            command.push(Word {
                text: std::mem::take(word),
                single_dollar: *single,
                line: start,
            });
            *active = false;
            *single = false;
        }
    };
    while let Some(c) = chars.next() {
        if c.is_control() && c != '\n' && c != '\t' {
            return Err(format!("run line {line}: control character"));
        }
        if c == '\\' && quote != Quote::Single {
            let next = chars
                .next()
                .ok_or_else(|| format!("run line {line}: dangling escape"))?;
            if next == '\n' {
                line += 1;
                if chars.peek().is_none() {
                    return Err(format!("run line {line}: dangling continuation"));
                }
                continue;
            }
            if !matches!(next, '\\' | '"' | ' ' | '\'')
                || (quote == Quote::Double && matches!(next, '\'' | ' '))
            {
                return Err(format!("run line {line}: unsupported escape"));
            }
            if !active {
                start = line;
                active = true;
            }
            word.push(next);
            continue;
        }
        if c == '#' && quote == Quote::Bare && !active {
            while chars.peek().is_some_and(|c| *c != '\n') {
                chars.next();
            }
            continue;
        }
        if quote == Quote::Bare && (c == '\n' || c == ' ' || c == '\t') {
            finish(
                &mut command,
                &mut word,
                &mut active,
                &mut single_dollar,
                start,
            );
            if c == '\n' {
                if !command.is_empty() {
                    out.push(std::mem::take(&mut command));
                }
                line += 1;
            }
            continue;
        }
        if c == '\n' {
            return Err(format!("run line {line}: newline inside quote"));
        }
        if !active {
            start = line;
            active = true;
        }
        match (quote, c) {
            (Quote::Bare, '\'') => quote = Quote::Single,
            (Quote::Bare, '"') => quote = Quote::Double,
            (Quote::Single, '\'') | (Quote::Double, '"') => quote = Quote::Bare,
            _ => {
                if c == '$' && quote == Quote::Single {
                    single_dollar = true;
                }
                word.push(c);
            }
        }
    }
    if quote != Quote::Bare {
        return Err(format!("run line {line}: unterminated quote"));
    }
    finish(
        &mut command,
        &mut word,
        &mut active,
        &mut single_dollar,
        start,
    );
    if !command.is_empty() {
        out.push(command);
    }
    Ok(out)
}

pub(super) fn basename(path: &str) -> Result<String, String> {
    let path = path.strip_prefix("./").unwrap_or(path);
    if path.is_empty()
        || path.starts_with('/')
        || path
            .split('/')
            .any(|c| c.is_empty() || c == ".." || c == ".")
        || !path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-. /".contains(c))
    {
        return Err(format!("unsupported file operand `{path}`"));
    }
    Ok(path.rsplit('/').next().unwrap().to_string())
}

fn repo(value: &str) -> bool {
    let parts: Vec<_> = value.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_- .".contains(c))
                && !p.contains(' ')
        })
}

fn selector(word: &Word) -> bool {
    (!word.single_dollar
        && word.text.split_whitespace().collect::<String>() == "${{github.ref_name}}")
        || (!word.text.is_empty()
            && !word.text.starts_with('-')
            && word
                .text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-/".contains(c)))
}

pub(super) fn uploads(
    script: &str,
    bound: Option<&[String]>,
) -> Result<Vec<(String, usize)>, String> {
    let mut result = Vec::new();
    let mut uploads = 0;
    for words in commands(script)? {
        let line = words[0].line;
        let error = |reason: &str| format!("run line {line}: {reason}");
        let argv: Vec<_> = words.iter().map(|w| w.text.as_str()).collect();
        if argv == ["set", "-euo", "pipefail"] {
            continue;
        }
        if argv.len() < 4 || argv[..3] != ["gh", "release", "upload"] {
            return Err(error(
                "unsupported executable script; expected direct gh release upload",
            ));
        }
        uploads += 1;
        if !selector(&words[3]) {
            return Err(error("unsupported release selector"));
        }
        let mut options = true;
        let mut repository = false;
        let mut clobber = false;
        let mut operands = 0;
        let mut i = 4;
        while i < words.len() {
            let word = &words[i];
            let value = word.text.as_str();
            if options && value == "--" {
                options = false;
                i += 1;
                continue;
            }
            if options && value == "--clobber" {
                if clobber {
                    return Err(error("duplicate --clobber"));
                }
                clobber = true;
                i += 1;
                continue;
            }
            if options && (value == "--repo" || value == "-R" || value.starts_with("--repo=")) {
                let target = if let Some(v) = value.strip_prefix("--repo=") {
                    v
                } else {
                    i += 1;
                    words
                        .get(i)
                        .ok_or_else(|| error("missing repo option value"))?
                        .text
                        .as_str()
                };
                if repository || !repo(target) {
                    return Err(error("invalid or repeated repo option"));
                }
                repository = true;
                i += 1;
                continue;
            }
            if options && value.starts_with('-') {
                return Err(error(&format!("unknown option `{value}`")));
            }
            operands += 1;
            if value.starts_with('$') && !word.single_dollar {
                let suffix = value
                    .strip_prefix("${ASSET_NAME}")
                    .or_else(|| value.strip_prefix("$ASSET_NAME"))
                    .ok_or_else(|| error(&format!("unresolved file operand `{value}`")))?;
                if !["", ".sha256", ".sigstore.json"].contains(&suffix) {
                    return Err(error(&format!("unsupported asset suffix in `{value}`")));
                }
                let names =
                    bound.ok_or_else(|| error(&format!("unbound ASSET_NAME in `{value}`")))?;
                for name in names {
                    result.push((format!("{name}{suffix}"), word.line));
                }
            } else {
                result.push((basename(value).map_err(|e| error(&e))?, word.line));
            }
            i += 1;
        }
        if operands == 0 {
            return Err(error("upload has no file operands"));
        }
    }
    if uploads == 0 {
        return Err("run: no upload declarations".to_string());
    }
    Ok(result)
}
