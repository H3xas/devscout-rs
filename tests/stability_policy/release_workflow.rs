use super::{
    release_shell as shell, release_templates as templates,
    release_yaml::{self as yaml, Node},
};
use std::collections::{BTreeMap, BTreeSet};

const PREFLIGHT: &str = "release-preflight";
const CHECKOUT: &str = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1";
const CRATES_AUTH: &str =
    "rust-lang/crates-io-auth-action@c6f97d42243bad5fab37ca0427f495c86d5b1a18";
const ATTEST: &str = "actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8";
const TOKEN: &str = "${{ secrets.GITHUB_TOKEN }}";
const CI_WAIVER: &str = "${{ vars.RELEASE_CI_WAIVER }}";
const TAG_PUSH: &str = "github.event_name == 'push'";
const MANUAL_PUBLISH: &str = "github.event_name == 'workflow_dispatch' && inputs.publish";
const NOTES_PATH: &str = "${{ needs.release-preflight.outputs.notes_path }}";
const CHECKOUT_ENV: &[(&str, &str)] = &[
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "core.autocrlf"),
    ("GIT_CONFIG_VALUE_0", "false"),
];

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

fn expect(node: &Node, key: &str, value: &str) -> Result<(), String> {
    let field = node.field(key)?;
    if field.scalar()? != value {
        return Err(field.error(&format!("{key} must be {value}")));
    }
    Ok(())
}

fn require_success(node: &Node, condition: Option<&str>) -> Result<(), String> {
    let fields = node.map()?;
    let actual = fields.get("if").map(Node::scalar).transpose()?;
    if actual != condition || fields.contains_key("continue-on-error") {
        return Err(node.error("expected a success-gated job or step"));
    }
    Ok(())
}

fn require_gates(job_id: &str, job: &Node) -> Result<(), String> {
    expect(job, "needs", PREFLIGHT)?;
    let condition = matches!(job_id, "build-release" | "sbom").then_some(TAG_PUSH);
    require_success(job, condition)?;
    require_passed_ci(job)
}

/// The job itself reads the CI result before it does anything else, because a
/// second attempt of a job does not run the jobs that it needs again.
fn require_passed_ci(job: &Node) -> Result<(), String> {
    expect(job.field("permissions")?, "actions", "read")?;
    let [checkout, check, ..] = job.field("steps")?.sequence()? else {
        return Err(job.error("expected checkout and the CI result check first"));
    };
    checkout.keys(&["uses"])?;
    expect(checkout, "uses", CHECKOUT)?;
    check.keys(&["name", "shell", "env", "run"])?;
    expect(check, "run", templates::CI_CHECK)?;
    expect(check, "shell", "bash")?;
    let env = check.field("env")?;
    env.keys(&["GITHUB_TOKEN", "RELEASE_CI_WAIVER"])?;
    expect(env, "GITHUB_TOKEN", TOKEN)?;
    expect(env, "RELEASE_CI_WAIVER", CI_WAIVER)
}

fn preflight(job: &Node) -> Result<(), String> {
    job.keys(&["name", "runs-on", "permissions", "outputs", "steps"])?;
    expect(job, "runs-on", "ubuntu-latest")?;
    let permissions = job.field("permissions")?;
    permissions.keys(&["contents"])?;
    expect(permissions, "contents", "read")?;
    let outputs = job.field("outputs")?;
    outputs.keys(&["notes_path"])?;
    expect(outputs, "notes_path", "${{ steps.notes.outputs.path }}")?;

    let [checkout, check] = job.field("steps")?.sequence()? else {
        return Err(job.error("preflight requires checkout and the notes checker"));
    };
    checkout.keys(&["uses"])?;
    expect(checkout, "uses", CHECKOUT)?;
    check.keys(&["name", "id", "shell", "run"])?;
    expect(check, "id", "notes")?;
    expect(check, "shell", "bash")?;
    let run = check.field("run")?;
    if run.scalar()?.replace("\r\n", "\n").trim() != templates::NOTES_CHECK {
        return Err(run.error("expected the pinned release notes checker"));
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
        CHECKOUT
        | "sigstore/cosign-installer@6f9f17788090df1f26f669e9d70d6ae9567deba6"
        | CRATES_AUTH => actual.is_empty(),
        "dtolnay/rust-toolchain@7e38f4b43b4db5c8dd498af069a4f6196df1d067" => {
            actual == BTreeMap::from([("toolchain", "stable")])
                || actual
                    == BTreeMap::from([
                        ("toolchain", "stable"),
                        ("targets", "${{ matrix.target }}"),
                    ])
        }
        ATTEST => bound && actual == BTreeMap::from([("subject-path", "${{ env.ASSET_NAME }}")]),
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
        let mut allowed = CHECKOUT_ENV.to_vec();
        allowed.push(("CARGO_TERM_COLOR", "always"));
        environment(env, &allowed)?;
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
        if job_id == PREFLIGHT {
            preflight(job)?;
            continue;
        }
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
        let release_job = matches!(job_id.as_str(), "build-release" | "sbom" | "crates-io");
        if release_job {
            require_gates(job_id, job)?;
        }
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
        let mut synced = false;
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
                let name = step.field("uses")?.scalar()?;
                if name == CRATES_AUTH && job_id != "crates-io" {
                    return Err(context(
                        step.error("crates.io authentication requires its publish job"),
                    ));
                }
                if name == ATTEST || name == CRATES_AUTH {
                    require_gates(job_id, job).map_err(context)?;
                }
                if release_job || name == ATTEST {
                    require_success(step, (name == CRATES_AUTH).then_some(MANUAL_PUBLISH))
                        .map_err(context)?;
                }
                action(step, bound).map_err(context)?;
                continue;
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
            let script_text = script.trim();
            if script_text == templates::CI_CHECK {
                require_gates(job_id, job).map_err(context)?;
                continue;
            }
            if script_text == templates::NOTES_SYNC {
                require_gates(job_id, job).map_err(context)?;
                require_success(step, None).map_err(context)?;
                expect(step, "shell", "bash").map_err(context)?;
                let env = step.field("env")?;
                env.keys(&["GITHUB_TOKEN", "RELEASE_NOTES_PATH"])?;
                expect(env, "GITHUB_TOKEN", TOKEN).map_err(context)?;
                expect(env, "RELEASE_NOTES_PATH", NOTES_PATH).map_err(context)?;
                if synced {
                    return Err(context(run.error("duplicate release notes sync")));
                }
                synced = true;
                continue;
            }
            let publish = script_text == templates::SCRIPT_8;
            if publish && job_id != "crates-io" {
                return Err(context(run.error("cargo publish requires its publish job")));
            }
            if release_job {
                require_success(step, publish.then_some(MANUAL_PUBLISH)).map_err(context)?;
            }
            if let Some(env) = step.map()?.get("env") {
                environment(
                    env,
                    &[
                        ("GITHUB_TOKEN", TOKEN),
                        ("CARGO_REGISTRY_TOKEN", "${{ steps.auth.outputs.token }}"),
                    ],
                )
                .map_err(context)?;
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
            if publish || templates::NONPUBLISHING.contains(&script_text) {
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
            require_gates(job_id, job).map_err(context)?;
            require_success(step, None).map_err(context)?;
            if !synced {
                return Err(context(
                    run.error("upload requires successful release notes sync first"),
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
    jobs.field(PREFLIGHT)?;
    let env = root.field("env")?;
    for (key, value) in CHECKOUT_ENV {
        expect(env, key, value)?;
    }
    Ok(inventory)
}
