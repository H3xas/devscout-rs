use super::{
    release_shell as shell, release_templates as templates,
    release_yaml::{self as yaml, Node},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub(super) struct Inventory {
    pub assets: BTreeMap<String, String>,
    pub binaries: BTreeSet<String>,
}

fn environment(node: &Node, allowed: &[(&str, &str)]) -> Result<(), String> {
    for (key, value) in node.map()? {
        if !allowed
            .iter()
            .any(|(k, v)| key == k && value.scalar().is_ok_and(|s| s == *v))
        {
            return Err(value.error(&format!("unsupported env binding {key}")));
        }
    }
    Ok(())
}

fn matrix(job: &Node) -> Result<Option<Vec<String>>, String> {
    let Some(strategy) = job.map()?.get("strategy") else {
        return Ok(None);
    };
    strategy.keys(&["fail-fast", "matrix"])?;
    if let Some(fail) = strategy.map()?.get("fail-fast") {
        if !["false", "true"].contains(&fail.scalar()?) {
            return Err(fail.error("unsupported fail-fast"));
        }
    }
    let m = strategy.field("matrix")?;
    m.keys(&["include"])?;
    let rows = m.field("include")?.sequence()?;
    let mut names = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        for value in row.map()?.values() {
            let s = value.literal_string()?;
            if s.contains("${") {
                return Err(value.error(&format!(
                    "matrix include row {} must contain literal strings",
                    i + 1
                )));
            }
        }
        for key in ["os", "target", "os_name", "arch", "ext"] {
            row.field(key)?.scalar()?;
        }
        for key in ["os", "target"] {
            let value = row.field(key)?;
            let text = value.scalar()?;
            if text.is_empty()
                || !text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
            {
                return Err(value.error(&format!("unsafe matrix {key}")));
            }
        }
        let os = row.field("os_name")?.scalar()?;
        let arch = row.field("arch")?.scalar()?;
        let ext = row.field("ext")?.scalar()?;
        if !os.starts_with(|c: char| c.is_ascii_lowercase())
            || !os
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            || arch.is_empty()
            || !arch
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            || !["", ".exe"].contains(&ext)
        {
            return Err(row.error("unsupported matrix filename tuple"));
        }
        let name = format!("devscout-{os}-{arch}{ext}");
        if names.contains(&name) {
            return Err(row.error(&format!("duplicate matrix basename {name}")));
        }
        names.push(name);
    }
    Ok(Some(names))
}

fn binding(script: &str) -> bool {
    fn value(mut text: &str) -> bool {
        let Some(rest) = text.strip_prefix("\"devscout-") else {
            return false;
        };
        text = rest;
        for (index, key) in ["matrix.os_name", "matrix.arch", "matrix.ext"]
            .into_iter()
            .enumerate()
        {
            let Some(rest) = text.strip_prefix("${{") else {
                return false;
            };
            let Some((expression, rest)) = rest.split_once("}}") else {
                return false;
            };
            if expression.trim() != key {
                return false;
            }
            text = rest;
            if index == 0 {
                let Some(rest) = text.strip_prefix('-') else {
                    return false;
                };
                text = rest;
            }
        }
        text == "\""
    }
    let mut lines = Vec::new();
    let mut count = 0;
    for line in script.trim().lines() {
        if let Some(rhs) = line.strip_prefix("ASSET_NAME=") {
            if !value(rhs) {
                return false;
            }
            count += 1;
            lines.push("ASSET_NAME=<binding>".to_string());
        } else {
            lines.push(line.to_string());
        }
    }
    let expected: Vec<_> = templates::BINDING
        .lines()
        .map(|line| {
            if line.starts_with("ASSET_NAME=") {
                "ASSET_NAME=<binding>"
            } else {
                line
            }
        })
        .collect();
    count == 1 && lines.iter().map(String::as_str).eq(expected)
}

fn action(step: &Node, bound: bool) -> Result<(), String> {
    let name = step.field("uses")?.scalar()?;
    let empty = BTreeMap::new();
    let inputs = step
        .map()?
        .get("with")
        .map(Node::map)
        .transpose()?
        .unwrap_or(&empty);
    let actual: BTreeMap<_, _> = inputs
        .iter()
        .map(|(k, v)| Ok((k.as_str(), v.scalar()?)))
        .collect::<Result<_, String>>()?;
    let allowed = match name {
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
        | "sigstore/cosign-installer@6f9f17788090df1f26f669e9d70d6ae9567deba6"
        | "rust-lang/crates-io-auth-action@c6f97d42243bad5fab37ca0427f495c86d5b1a18" => {
            actual.is_empty()
        }
        "dtolnay/rust-toolchain@7e38f4b43b4db5c8dd498af069a4f6196df1d067" => {
            actual == BTreeMap::from([("toolchain", "stable")])
                || actual
                    == BTreeMap::from([
                        ("toolchain", "stable"),
                        ("targets", "${{ matrix.target }}"),
                    ])
        }
        "actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8" => {
            bound && actual == BTreeMap::from([("subject-path", "${{ env.ASSET_NAME }}")])
        }
        _ => false,
    };
    if !allowed || step.map()?.contains_key("env") {
        return Err(step.error(&format!("unsupported action or inputs `{name}`")));
    }
    Ok(())
}

pub(super) fn extract(source: &str) -> Result<Inventory, String> {
    let root = yaml::parse(source)?;
    root.keys(&[
        "name",
        "on",
        "permissions",
        "env",
        "jobs",
        "concurrency",
        "run-name",
    ])?;
    if let Some(env) = root.map()?.get("env") {
        environment(env, &[("CARGO_TERM_COLOR", "always")])?;
    }
    let jobs = root.field("jobs")?;
    if jobs.map()?.is_empty() {
        return Err(jobs.error("jobs must not be empty"));
    }
    let mut inventory = Inventory {
        assets: BTreeMap::new(),
        binaries: BTreeSet::new(),
    };
    for (job_id, job) in jobs.map()? {
        job.keys(&[
            "name",
            "if",
            "runs-on",
            "permissions",
            "strategy",
            "steps",
            "env",
            "needs",
            "timeout-minutes",
            "continue-on-error",
            "concurrency",
        ])?;
        if let Some(env) = job.map()?.get("env") {
            environment(env, &[("CARGO_TERM_COLOR", "always")])?;
        }
        let default_bash = job
            .map()?
            .get("runs-on")
            .and_then(|n| n.scalar().ok())
            .is_some_and(|s| s.starts_with("ubuntu-") || s.starts_with("macos-"));
        let names = matrix(job)?;
        let steps = job.field("steps")?.sequence()?;
        let mut bound = false;
        for (index, step) in steps.iter().enumerate() {
            let context = |e: String| format!("job {job_id} step {}: {e}", index + 1);
            let apply = || -> Result<(), String> {
                step.keys(&[
                    "name",
                    "id",
                    "if",
                    "uses",
                    "run",
                    "shell",
                    "env",
                    "with",
                    "timeout-minutes",
                    "continue-on-error",
                ])?;
                if let Some(s) = step.map()?.get("shell") {
                    if s.scalar()? != "bash" || step.map()?.contains_key("uses") {
                        return Err(s.error("unsupported shell override"));
                    }
                }
                if step.map()?.contains_key("run") == step.map()?.contains_key("uses") {
                    return Err(step.error("expected exactly one run or uses"));
                }
                Ok(())
            };
            apply().map_err(context)?;
            if step.map()?.contains_key("uses") {
                action(step, bound).map_err(context)?;
                continue;
            }
            if let Some(env) = step.map()?.get("env") {
                environment(
                    env,
                    &[
                        ("GITHUB_TOKEN", "${{ secrets.GITHUB_TOKEN }}"),
                        ("CARGO_REGISTRY_TOKEN", "${{ steps.auth.outputs.token }}"),
                    ],
                )
                .map_err(context)?;
            }
            if step.map()?.contains_key("with") {
                return Err(context(step.error("run step has action inputs")));
            }
            let run = step.field("run")?;
            let script = run.scalar()?.replace("\r\n", "\n");
            if script
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            {
                return Err(context(run.error("control character in run")));
            }
            if binding(&script) {
                if !step.map()?.contains_key("shell") {
                    return Err(context(run.error("binding requires explicit bash")));
                }

                if bound {
                    return Err(context(run.error("duplicate ASSET_NAME binding")));
                }
                let names = names
                    .as_ref()
                    .ok_or_else(|| context(run.error("binding requires matrix include")))?;
                inventory.binaries.extend(names.iter().cloned());
                bound = true;
                continue;
            }
            if templates::NONPUBLISHING.iter().any(|s| script.trim() == *s) {
                if !default_bash
                    && !step.map()?.contains_key("shell")
                    && (script.contains('\n') || script.contains("||"))
                {
                    return Err(context(run.error("shell-sensitive template requires bash")));
                }
                if script.contains("$ASSET_NAME") && !bound {
                    return Err(context(run.error("ASSET_NAME used before export")));
                }
                continue;
            }
            let files = shell::uploads(&script, if bound { names.as_deref() } else { None })
                .map_err(|e| context(run.error(&e)))?;
            if !default_bash && !step.map()?.contains_key("shell") {
                return Err(context(
                    run.error("upload requires explicit bash for this runner"),
                ));
            }
            for (name, line) in files {
                let location = format!(
                    "release.yml:{} job {job_id} step {} run line {line}",
                    run.line,
                    index + 1
                );
                if let Some(previous) = inventory.assets.insert(name.clone(), location.clone()) {
                    return Err(format!(
                        "{location}: duplicate published basename `{name}` also at {previous}"
                    ));
                }
            }
        }
    }
    if inventory.assets.is_empty() {
        return Err("release.yml: empty upload inventory".to_string());
    }
    Ok(inventory)
}
