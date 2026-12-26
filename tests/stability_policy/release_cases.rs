use super::*;

fn replace(source: &str, from: &str, to: &str) -> String {
    assert_eq!(source.matches(from).count(), 1, "mutation anchor {from:?}");
    source.replacen(from, to, 1)
}

fn remove_row(policy: &str, declaration: &str) -> String {
    replace(policy, &format!("{declaration}\n"), "")
}

fn refused(workflow: &str, policy: &str, phrase: &str) {
    let errors = coverage(workflow, policy).unwrap_err().join("\n");
    assert!(
        errors.starts_with("release asset policy refused:"),
        "{errors}"
    );
    assert!(
        errors.contains("release.yml") || errors.contains("stability.md"),
        "unlocated refusal: {errors}"
    );
    assert!(errors.contains(phrase), "missing {phrase:?}: {errors}");
}

fn row(policy: &str, prefix: &str) -> String {
    let rows: Vec<_> = policy
        .lines()
        .filter(|s| s.starts_with(&format!("| {prefix}")))
        .collect();
    assert_eq!(rows.len(), 1);
    rows[0].to_string()
}

#[test]
fn release_asset_policy_ac_1_support_matrix_contract() {
    let (workflow, policy) = real();
    coverage(&workflow, &policy).unwrap();
    let contract = read("docs/reference/support-matrix.md").unwrap();
    assert_eq!(
        visible_markdown(&contract)
            .lines()
            .filter(|s| *s == "## The data file")
            .count(),
        1
    );
    let matrix = row(&policy, "Release support matrix:");
    for phrase in [
        "keys may be added without a schema bump",
        "renaming",
        "removing",
        "changing the meaning",
        "requires a `schema_version` bump",
        "independent",
        "release `version`",
        "query-answer schema version",
        "support-matrix.md#the-data-file",
    ] {
        refused(
            &workflow,
            &replace(&policy, &matrix, &matrix.replace(phrase, "changed")),
            "support-matrix",
        );
    }
    refused(
        &workflow,
        &remove_row(&policy, &matrix),
        "support-matrix.json",
    );
    refused(
        &workflow,
        &replace(&policy, &matrix, &format!("{matrix}\n{matrix}")),
        "requires one row",
    );
}

#[test]
fn release_asset_policy_ac_2_census_contract() {
    let (workflow, policy) = real();
    let census = row(&policy, "`init` census label text");
    coverage(&workflow, &policy).unwrap();
    for phrase in [
        "language",
        "supporting-input",
        "people",
        "scripts",
        "Human text output",
    ] {
        refused(
            &workflow,
            &replace(&policy, &census, &census.replace(phrase, "changed")),
            "census note",
        );
    }
    refused(
        &workflow,
        &remove_row(&policy, &census),
        "init census label text",
    );
    refused(
        &workflow,
        &replace(&policy, &census, &format!("{census}\n{census}")),
        "requires one row",
    );
    refused(
        &workflow,
        &replace(
            &policy,
            &census,
            &census.replace("| output |", "| format |"),
        ),
        "wrong kind/tier",
    );
    let removed = remove_row(&policy, &census);
    for tier in ["Stable", "Experimental", "Internal"] {
        let offset = removed.find(&format!("## {tier}")).unwrap();
        let table = removed[offset..].find("| --- | --- | --- |").unwrap() + offset;
        let end = removed[table..].find('\n').unwrap() + table;
        let mut moved = removed.clone();
        moved.insert_str(end, &format!("\n{census}"));
        refused(&workflow, &moved, "wrong kind/tier");
    }
}

#[test]
fn release_asset_policy_ac_3_group_tiers_and_exact_matching() {
    let (workflow, policy) = real();
    for (prefix, _, kind, tier) in GROUPS {
        let declaration = row(&policy, &format!("{prefix}:"));
        refused(&workflow, &remove_row(&policy, &declaration), prefix);
        refused(
            &workflow,
            &replace(
                &policy,
                &declaration,
                &format!("{declaration}\n{declaration}"),
            ),
            "requires one row",
        );
        let wrong_kind = if kind == "format" {
            "artifact"
        } else {
            "format"
        };
        refused(
            &workflow,
            &replace(
                &policy,
                &declaration,
                &declaration.replace(&format!("| {kind} |"), &format!("| {wrong_kind} |")),
            ),
            "wrong kind/tier",
        );
        for other in super::super::TIERS.into_iter().filter(|t| *t != tier) {
            let removed = remove_row(&policy, &declaration);
            let heading = format!("## {other}");
            let offset = removed.find(&heading).unwrap();
            let table = removed[offset..].find("| --- | --- | --- |").unwrap() + offset;
            let end = removed[table..].find('\n').unwrap() + table;
            let mut moved = removed.clone();
            moved.insert_str(end, &format!("\n{declaration}"));
            refused(&workflow, &moved, "wrong kind/tier");
        }
    }
    let binary = row(&policy, "Release binaries:");
    refused(
        &workflow,
        &replace(
            &policy,
            &binary,
            &binary.replace("devscout-<os_name>-<arch><ext>", "devscout-*"),
        ),
        "requires one row",
    );
    let overlap =
        format!("{binary}\n| Release asset: `devscout-linux-x86_64` | artifact | Duplicate. |");
    refused(
        &workflow,
        &replace(&policy, &binary, &overlap),
        "overlapping asset",
    );
    let inventory = release_workflow::extract(&workflow).unwrap();
    assert!(!inventory.binaries.contains("devscout-sbom.cdx.json"));
    assert!(inventory
        .binaries
        .iter()
        .all(|s| !s.ends_with(".sha256") && !s.ends_with(".sigstore.json")));
}

#[test]
fn release_asset_policy_ac_4_workflow_inventory() {
    let (workflow, policy) = real();
    let report = coverage(&workflow, &policy).unwrap();
    let expected: BTreeSet<_> = [
        "devscout-linux-x86_64",
        "devscout-macos-aarch64",
        "devscout-windows-x86_64.exe",
    ]
    .into_iter()
    .flat_map(|s| {
        [
            s.to_string(),
            format!("{s}.sha256"),
            format!("{s}.sigstore.json"),
        ]
    })
    .chain([
        "devscout-sbom.cdx.json".to_string(),
        "support-matrix.json".to_string(),
    ])
    .collect();
    assert_eq!(report.assets, expected);
    let upload = "docs/reference/support-matrix.json --clobber";
    let changed = replace(
        &workflow,
        upload,
        "docs/reference/support-matrix.json docs/reference/new-contract.json --clobber",
    );
    refused(&changed, &policy, "new-contract.json");
    let support = row(&policy, "Release support matrix:");
    let expanded = replace(
        &policy,
        &support,
        &format!(
            "{support}\n| Release asset: `new-contract.json` | format | A fixture contract. |"
        ),
    );
    assert_eq!(coverage(&changed, &expanded).unwrap().assets.len(), 12);
    let extra_job = r#"
  extra:
    needs: release-preflight
    runs-on: ubuntu-latest
    permissions:
      actions: read
      contents: write
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
      - name: Require passed CI for the exact commit
        shell: bash
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          RELEASE_CI_WAIVER: ${{ vars.RELEASE_CI_WAIVER }}
        run: bash tools/require-passed-ci.sh
      - shell: bash
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          RELEASE_NOTES_PATH: ${{ needs.release-preflight.outputs.notes_path }}
        run: bash tools/sync-release-notes.sh "$GITHUB_REF_NAME" "$RELEASE_NOTES_PATH"
      - run: gh release upload v1 --repo owner/repo --clobber 'docs/reference/new-contract.json'
"#;
    refused(
        &format!("{workflow}{extra_job}"),
        &policy,
        "new-contract.json",
    );
    coverage(&format!("{workflow}{extra_job}"), &expanded).unwrap();
    let changed = replace(
        &workflow,
        upload,
        "--repo=owner/repo --clobber -- './docs/reference/support-matrix.json'",
    );
    coverage(&changed, &policy).unwrap();
    let changed = replace(&workflow, "          - os: windows-latest", "          - os: ubuntu-latest\n            target: aarch64-unknown-linux-gnu\n            os_name: linux\n            arch: aarch64\n            ext: \"\"\n          - os: windows-latest");
    assert_eq!(coverage(&changed, &policy).unwrap().assets.len(), 14);
}

#[test]
fn release_asset_policy_ac_5_shell_refusals() {
    let (workflow, policy) = real();
    let operand = "docs/reference/support-matrix.json --clobber";
    for (bad, reason) in [
        ("$UNKNOWN --clobber", "unresolved file operand"),
        ("*.json --clobber", "unsupported file operand"),
        ("$(echo file) --clobber", "unresolved file operand"),
        (
            "support-matrix.json#display --clobber",
            "unsupported file operand",
        ),
        (
            "../support-matrix.json --clobber",
            "unsupported file operand",
        ),
        (
            "/tmp/support-matrix.json --clobber",
            "unsupported file operand",
        ),
        (
            "support-matrix.json --repo $REPO",
            "invalid or repeated repo",
        ),
        ("--clobber", "no file operands"),
        ("support-matrix.json --unknown", "unknown option"),
        ("support-matrix.json --repo", "missing repo"),
        (
            "support-matrix.json --repo a/b -R c/d",
            "invalid or repeated repo",
        ),
        ("support-matrix.json; echo ok", "unsupported file operand"),
        ("'support-matrix.json", "unterminated quote"),
        ("'$ASSET_NAME'", "unsupported file operand"),
        (
            "support-matrix.json docs/support-matrix.json",
            "duplicate published basename",
        ),
        ("support-matrix.json \\", "dangling escape"),
    ] {
        let changed = replace(&workflow, operand, bad);
        refused(&changed, &policy, reason);
    }
    for script in [
        "bash publish.sh",
        "eval publish",
        "$UPLOAD v1 file",
        "echo 'gh release upload v1 file'",
        "gh release upload v1 support-matrix.json\neval publish",
    ] {
        let source = format!(
            "jobs:\n  extra:\n    steps:\n      - run: |\n{}\n",
            script
                .lines()
                .map(|s| format!("          {s}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        refused(&source, &policy, "unsupported executable script");
    }
}

#[test]
fn release_asset_policy_ac_5_workflow_structure_refusals() {
    let (workflow, policy) = real();
    for (bad, reason) in [
        ("", "one nonempty document"),
        ("jobs: [", "YAML parse error"),
        ("jobs: {}", "jobs must not be empty"),
        ("name: Release", "missing jobs"),
        ("jobs: {one: {steps: []}}", "nonempty sequence"),
        ("jobs: {one: {uses: local}}", "unsupported key uses"),
        (
            "jobs: {one: {steps: [{name: empty}]}}",
            "exactly one run or uses",
        ),
        (
            "jobs: {one: {steps: [{uses: ./publisher}]}}",
            "unsupported action",
        ),
        ("jobs: &jobs {}", "anchors, aliases and tags"),
        ("jobs: {}\n---\njobs: {}", "one complete document"),
        ("jobs: {}\njobs: {}", "duplicate key jobs"),
        ("jobs: null", "null scalar"),
        ("? [one, two]\n: value", "expected scalar string"),
    ] {
        refused(bad, &policy, reason);
    }
    for (from, to, reason) in [
        ("          - os: windows-latest", "          - os: ubuntu-latest\n            target: x86_64-unknown-linux-gnu\n            os_name: linux\n            arch: x86_64\n            ext: \"\"\n          - os: windows-latest", "duplicate matrix basename"),
        ("            os_name: linux", "            os_name: ${{ github.event }}", "literal strings"),
        ("            os_name: linux", "            os_name: linux\n            os_name: macos", "duplicate key os_name"),
        ("            arch: aarch64", "            unused: value", "missing arch"),
        ("            ext: \".exe\"", "            ext: \".zip\"", "unsupported matrix filename"),
        ("        include:", "        os: [linux]\n        include:", "unsupported key os"),
        ("      matrix:", "      matrix: ${{ fromJSON(inputs.matrix) }}\n      unused:", "unsupported key unused"),
        ("          ASSET_NAME=\"devscout-${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}\"", "          ASSET_NAME=\"devscout-${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}\"\n          ASSET_NAME=other", "unsupported executable script"),
        ("          echo \"ASSET_NAME=$ASSET_NAME\" >> \"$GITHUB_ENV\"", "          echo ignored", "unsupported executable script"),
        ("          BIN_NAME=\"devscout${{ matrix.ext }}\"", "          BIN_NAME=other", "unsupported executable script"),
        ("  CARGO_TERM_COLOR: always", "  ASSET_NAME: shadow", "unsupported env binding ASSET_NAME"),
        ("        run: cargo install cargo-cyclonedx --locked", "        run: bash upload.sh", "unsupported executable script"),
        ("uses: sigstore/cosign-installer@6f9f17788090df1f26f669e9d70d6ae9567deba6", "uses: vendor/upload@v1", "unsupported action"),
        ("          subject-path: ${{ env.ASSET_NAME }}", "          subject-path: changed", "unsupported action"),
        ("      - name: Upload support matrix", "      - name: Upload support matrix\n        working-directory: elsewhere", "unsupported key working-directory"),
    ] { refused(&replace(&workflow, from, to), &policy, reason); }
    let unbound =
        "jobs:\n  literal:\n    steps:\n      - run: gh release upload v1 \"$ASSET_NAME\"\n";
    refused(unbound, &policy, "unbound ASSET_NAME");
    let mut no_uploads = workflow.clone();
    no_uploads = replace(&no_uploads, "gh release upload \"${{ github.ref_name }}\" \\\n            \"$ASSET_NAME\" \"$ASSET_NAME.sha256\" \"$ASSET_NAME.sigstore.json\" \\\n            --clobber", "cargo install cargo-cyclonedx --locked");
    no_uploads = replace(
        &no_uploads,
        "gh release upload \"${{ github.ref_name }}\" devscout-sbom.cdx.json --clobber",
        "cargo install cargo-cyclonedx --locked",
    );
    no_uploads = replace(
        &no_uploads,
        "gh release upload \"${{ github.ref_name }}\" docs/reference/support-matrix.json --clobber",
        "cargo install cargo-cyclonedx --locked",
    );
    refused(&no_uploads, &policy, "empty upload inventory");
    let mixed = format!("{workflow}\n  unknown:\n    steps:\n      - run: bash hidden-upload.sh\n");
    refused(&mixed, &policy, "unsupported executable script");
}

#[test]
fn release_asset_policy_ac_5_policy_refusals_and_decoys() {
    let (workflow, policy) = real();
    let support = row(&policy, "Release support matrix:");
    let removed = remove_row(&policy, &support);
    for decoy in [
        support.clone(),
        format!("```md\n{support}\n```"),
        format!("<!--\n{support}\n-->"),
        format!("A prose mention: {support}"),
    ] {
        refused(
            &workflow,
            &format!("{removed}\n{decoy}"),
            "support-matrix.json",
        );
    }
    refused(
        &workflow,
        &replace(&policy, "## Stable", "## Stable\n\n## Stable"),
        "duplicate or missing Stable",
    );
    refused(
        &workflow,
        &replace(
            &policy,
            "| Surface | Kind | Note |\n| --- | --- | --- |\n| `init`",
            "| Surface | Kind | Note |\n| bad | --- | --- |\n| `init`",
        ),
        "malformed separator",
    );
    let binary = row(&policy, "Release binaries:");
    for (pattern, reason) in [
        ("", "unsupported file operand"),
        ("foo/<os_name>", "unsupported file operand"),
        ("devscout-*", "unsupported file operand"),
        ("<unknown>", "unsupported file operand"),
    ] {
        let extra = format!("{binary}\n| Release asset: `{pattern}` | format | Invalid fixture. |");
        refused(&workflow, &replace(&policy, &binary, &extra), reason);
    }
    let commented = format!("# gh release upload v1 ignored.json\n{workflow}");
    coverage(&commented, &policy).unwrap();
    let upload = "docs/reference/support-matrix.json --clobber";
    let commented = replace(
        &workflow,
        upload,
        "docs/reference/support-matrix.json --clobber # ignored.json",
    );
    coverage(&commented, &policy).unwrap();
    let fenced = format!("```md\n## Stable\n{support}\n```\n{policy}");
    coverage(&workflow, &fenced).unwrap();
    let scripts =
        "gh release upload 'v1' --repo owner/repo \\\n  './docs/some file.json' --clobber\n";
    assert_eq!(
        release_shell::uploads(scripts, None).unwrap()[0].0,
        "some file.json"
    );
    assert!(
        release_shell::uploads("gh release upload v1 file \\\n", None)
            .unwrap_err()
            .contains("dangling continuation")
    );
    assert!(release_shell::uploads("gh release upload v1 file\neval hidden", None).is_err());
    assert!(
        read("tests/stability_policy/no-such-input.yml").unwrap_err()[0]
            .contains("release asset policy refused")
    );
}

#[test]
fn release_asset_policy_ac_5_expression_boundaries() {
    let (workflow, policy) = real();
    refused(
        &replace(
            &workflow,
            "            target: aarch64-apple-darwin",
            "            target: aarch64-apple-darwin; gh release upload v1 hidden.json",
        ),
        &policy,
        "unsafe matrix target",
    );
    refused(
        &replace(
            &workflow,
            "ASSET_NAME=\"devscout-${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}\"",
            "ASSET_NAME=\"devscout- ${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}\"",
        ),
        &policy,
        "unsupported executable script",
    );
    let changed = replace(
        &workflow,
        "ASSET_NAME=\"devscout-${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}\"",
        "ASSET_NAME=\"devscout-${{matrix.os_name}}-${{ matrix.arch}}${{matrix.ext }}\"",
    );
    coverage(&changed, &policy).unwrap();
    assert!(
        release_shell::uploads("# hidden\0\ngh release upload v1 file", None)
            .unwrap_err()
            .contains("control character")
    );
    assert!(
        release_shell::uploads("gh release upload v1 \"some\\ file\"", None)
            .unwrap_err()
            .contains("unsupported escape")
    );
}

#[test]
fn release_asset_policy_ac_5_binding_and_matrix_admission() {
    let (workflow, policy) = real();
    let early = replace(&workflow, "      - name: Package binary + sha256 sidecar", "      - run: gh release upload v1 \"$ASSET_NAME\"\n      - name: Package binary + sha256 sidecar");
    refused(&early, &policy, "unbound ASSET_NAME");
    let binding_step = format!(
        "      - shell: bash\n        run: |\n{}\n",
        release_templates::BINDING
            .lines()
            .map(|l| format!("          {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let duplicate = replace(
        &workflow,
        "      - name: Attest build provenance",
        &format!("{binding_step}      - name: Attest build provenance"),
    );
    refused(&duplicate, &policy, "duplicate ASSET_NAME binding");
    let literal_matrix = replace(
        &workflow,
        "    name: Generate SBOM",
        "    name: Generate SBOM\n    strategy:\n      matrix:\n        os: [linux]",
    );
    refused(&literal_matrix, &policy, "unsupported key os");
    for (from, to, reason) in [
        (
            "        include:",
            "        include: []",
            "YAML parse error",
        ),
        (
            "            os_name: linux",
            "            os_name: ''",
            "unsupported matrix filename tuple",
        ),
        (
            "            os_name: linux",
            "            os_name: true",
            "literal strings",
        ),
        (
            "            os_name: linux",
            "            os_name: [linux]",
            "expected scalar string",
        ),
        (
            "          - os: ubuntu-latest",
            "          - os: null",
            "null scalar",
        ),
        (
            "        run: cargo install cargo-cyclonedx --locked",
            "        run: cargo install cargo-cyclonedx --locked\n        uses: vendor/upload@v1",
            "exactly one run or uses",
        ),
        (
            "            os_name: linux",
            "            os_name: !custom linux",
            "anchors, aliases and tags",
        ),
        (
            "    name: Generate SBOM",
            "    name: Generate SBOM\n    defaults:\n      run:\n        shell: custom",
            "unsupported key defaults",
        ),
    ] {
        refused(&replace(&workflow, from, to), &policy, reason);
    }
    let census = row(&policy, "`init` census label text");
    refused(
        &workflow,
        &replace(
            &policy,
            &census,
            &census.replace("scripts should not parse", "scripts should parse"),
        ),
        "scripts should not parse",
    );
    let changed = workflow.replace("\n", "\r\n");
    coverage(&changed, &policy).unwrap();
}

#[test]
fn release_asset_policy_ac_5_execution_shell_admission() {
    let (workflow, policy) = real();
    let package = "      - name: Package binary + sha256 sidecar\n        shell: bash";
    refused(
        &replace(
            &workflow,
            package,
            "      - name: Package binary + sha256 sidecar",
        ),
        &policy,
        "binding requires explicit bash",
    );
    let step = "      - name: Upload release assets\n        shell: bash";
    refused(
        &replace(&workflow, step, "      - name: Upload release assets"),
        &policy,
        "upload requires explicit bash for this runner",
    );
    let changed = replace(
        &workflow,
        "      - name: Upload support matrix",
        "      - run: gh release upload v1 extra.json\n      - name: Upload support matrix",
    );
    refused(&changed, &policy, "extra.json");
}

#[test]
fn release_asset_policy_ac_5_nonpublisher_shell_context() {
    let (workflow, policy) = real();
    let step = "      - name: Sign binary (cosign, keyless)\n        shell: bash";
    refused(
        &replace(
            &workflow,
            step,
            "      - name: Sign binary (cosign, keyless)",
        ),
        &policy,
        "shell-sensitive template requires bash",
    );
}

#[test]
fn release_asset_policy_ac_5_audited_script_controls() {
    let (workflow, policy) = real();
    let changed = replace(
        &workflow,
        "        run: cargo install cargo-cyclonedx --locked",
        "        run: \"\\fcargo install cargo-cyclonedx --locked\"",
    );
    refused(&changed, &policy, "control character in run");
}

#[test]
fn release_asset_policy_requires_successful_notes_preflight() {
    let (workflow, policy) = real();
    for job in ["build-release", "sbom", "crates-io"] {
        let job_line = format!("  {job}:\n");
        let dependency = format!("{job_line}    needs: release-preflight\n");
        refused(
            &replace(&workflow, &dependency, &job_line),
            &policy,
            "missing needs",
        );
        refused(
            &replace(
                &workflow,
                &dependency,
                &format!("{dependency}    continue-on-error: true\n"),
            ),
            &policy,
            "expected a success-gated job or step",
        );
    }
    for (from, to, reason) in [
        (
            "    needs: release-preflight\n    name: crates.io publish",
            "    needs: release-preflight\n    if: always()\n    name: crates.io publish",
            "expected a success-gated job or step",
        ),
        (
            "  release-preflight:\n",
            "  release-preflight:\n    continue-on-error: true\n",
            "unsupported key continue-on-error",
        ),
        (
            "        id: notes\n",
            "        id: notes\n        continue-on-error: true\n",
            "unsupported key continue-on-error",
        ),
        (
            "          notes_file=$(python3 tools/check-release-notes.py \"$GITHUB_REF_NAME\")",
            "          notes_file=$(python3 tools/check-release-notes.py \"$GITHUB_REF_NAME\" || true)",
            "expected the pinned release notes checker",
        ),
        (
            "          if [[ \"$GITHUB_REF_TYPE\" != tag ]]; then",
            "          if false; then",
            "expected the pinned release notes checker",
        ),
        (
            "      notes_path: ${{ steps.notes.outputs.path }}",
            "      notes_path: release-notes/1.0.0.md",
            "notes_path must be",
        ),
        (
            "  GIT_CONFIG_VALUE_0: \"false\"\n",
            "",
            "missing GIT_CONFIG_VALUE_0",
        ),
        (
            "      - name: Upload release assets\n        shell: bash",
            "      - name: Upload release assets\n        if: always()\n        shell: bash",
            "expected a success-gated job or step",
        ),
        (
            "      - name: cargo publish\n        if: github.event_name == 'workflow_dispatch' && inputs.publish",
            "      - name: cargo publish\n        if: always()",
            "expected a success-gated job or step",
        ),
    ] {
        refused(&replace(&workflow, from, to), &policy, reason);
    }
}

#[test]
fn release_asset_policy_requires_sync_before_upload() {
    let (workflow, policy) = real();
    let upload = workflow
        .find("      - name: Upload release assets")
        .unwrap();
    let sync = workflow[..upload]
        .rfind("      - name: Sync release notes")
        .unwrap();
    let mut omitted = workflow.clone();
    omitted.replace_range(sync..upload, "");
    refused(
        &omitted,
        &policy,
        "upload requires successful release notes sync first",
    );
    let changed = workflow.replacen(
        "          RELEASE_NOTES_PATH: ${{ needs.release-preflight.outputs.notes_path }}",
        "          RELEASE_NOTES_PATH: release-notes/1.0.0.md",
        1,
    );
    refused(&changed, &policy, "RELEASE_NOTES_PATH must be");
    let masked = workflow.replacen(
        "      - name: Sync release notes",
        "      - name: Sync release notes\n        continue-on-error: true",
        1,
    );
    refused(&masked, &policy, "expected a success-gated job or step");
}

#[test]
fn release_asset_policy_ac_4_missing_groups_name_the_upload() {
    let (workflow, policy) = real();
    for (prefix, _, _, _) in GROUPS {
        let declaration = row(&policy, &format!("{prefix}:"));
        let failures = coverage(&workflow, &remove_row(&policy, &declaration))
            .unwrap_err()
            .join("\n");
        assert!(
            failures.contains("release.yml:")
                && failures.contains("job ")
                && failures.contains("step "),
            "missing workflow declaration for {prefix}: {failures}"
        );
    }
}

#[test]
fn release_asset_policy_ac_5_quoted_matrix_strings() {
    let (workflow, policy) = real();
    let changed = replace(&workflow, "            os_name: linux", "            os_name: linux\n            note: \"true\"\n            number: \"123\"\n            optional: \"\"");
    coverage(&changed, &policy).unwrap();
}

#[test]
fn release_asset_policy_ac_3_duplicates_name_candidate_rows() {
    let (workflow, policy) = real();
    let binary = row(&policy, "Release binaries:");
    let duplicate = replace(&policy, &binary, &format!("{binary}\n{binary}"));
    let errors = coverage(&workflow, &duplicate).unwrap_err().join("\n");
    assert!(
        errors.contains("duplicate") && errors.matches("stability.md Stable row").count() == 2,
        "missing duplicate row locations: {errors}"
    );
}

#[test]
fn release_ci_ac_6_each_release_job_requires_passed_ci_first() {
    let (workflow, policy) = real();
    coverage(&workflow, &policy).unwrap();
    let marker = "      - name: Require passed CI for the exact commit\n";
    let run = "        run: bash tools/require-passed-ci.sh\n";
    for job in ["build-release", "sbom", "crates-io"] {
        let start = workflow.find(&format!("  {job}:\n")).unwrap();
        // The same edit in this job alone; the other jobs keep their check.
        let edited = |from: &str, to: &str| {
            let (before, body) = workflow.split_at(start);
            assert!(body.contains(from), "{job}: {from}");
            format!("{before}{}", body.replacen(from, to, 1))
        };
        let check = {
            let body = &workflow[start..];
            let from = body.find(marker).unwrap();
            let to = body[from..].find(run).unwrap() + run.len();
            &body[from..from + to]
        };
        for (from, to, reason) in [
            (check, "", ""),
            (
                marker,
                "      - run: echo first\n      - name: Require passed CI for the exact commit\n",
                "",
            ),
            (
                run,
                "        run: bash tools/require-passed-ci.sh || true\n",
                "run must be",
            ),
            (
                run,
                "        run: bash tools/require-passed-ci.sh\n        continue-on-error: true\n",
                "unsupported key continue-on-error",
            ),
            (
                run,
                "        run: bash tools/require-passed-ci.sh\n        if: github.run_attempt == 1\n",
                "unsupported key if",
            ),
            (
                "      actions: read\n",
                "      actions: write\n",
                "actions must be read",
            ),
            (
                "${{ vars.RELEASE_CI_WAIVER }}",
                "${{ inputs.waiver }}",
                "RELEASE_CI_WAIVER must be",
            ),
        ] {
            refused(&edited(from, to), &policy, reason);
        }
    }
}
