# Self-upgrade and failure reports

> **Status: proposal, 2026-12-23.** Nothing on this page is implemented. The install and upgrade
> steps that work today are in [Install](../install.md) and
> [Upgrading](../guides/upgrading.md#replace-the-binary).

## Summary

- Add `devscout upgrade`. It finds, downloads, checks and swaps the binary using GitHub Releases
  only, and leaves the working version in place whenever a step fails.
- Fix the release pipeline first. Today a release is public before its files exist, and the Linux
  and Windows binaries do not start on every machine. An upgrade command would inherit both faults.
- When an upgrade fails, save a report built only from fixed codes, numbers and yes/no answers. It
  has no free-text field, so it cannot carry a path, a name or a URL.
- In a terminal, show the whole report and offer to open a prefilled GitHub issue. The user still
  presses Submit on GitHub.
- Do not create issues through `gh`. The reasons are [below](#why-not-create-the-issue-with-gh).
- Never check for updates in the background. "Queries never touch the network" stays literally true.

## What we measured

All of this was run against the published releases on 2026-12-23.

| Finding | Evidence |
| --- | --- |
| The install page did not produce a working command | Followed word for word, it ended in `devscout: command not found`, because the file kept its release name. Fixed alongside this proposal. |
| Releases are public before they are complete | From 0.3.0 to 0.10.0, 50 to 202 seconds passed between publishing and the last file arriving. The Windows binary for 0.10.0 arrived 134 seconds late. Anyone upgrading in that window gets a 404. |
| The Linux binary does not start on older hosts | It needs glibc 2.34. It fails on 2.31 (Ubuntu 20.04), and on 2.35 (Ubuntu 22.04) it runs but prints a loader warning on every start. |
| The Windows binary needs the Visual C++ runtime | It imports `VCRUNTIME140.dll`, which a clean Windows install may not have. Without it the program does not start. |
| Older hosts and Arm Linux need no code change | Built with `cargo zigbuild` for glibc 2.17, the same source runs on both hosts with no warning and writes a byte-identical `graph.json`. A cold `map` was about 15% slower in two runs each (0.90 s against 0.78 s). The Arm build compiles; it was not run. |
| crates.io is not a source for "latest" | Version 0.4.0 never reached it. |
| Overwriting a running binary fails, renaming over it works | On Linux, `cp` answers "Text file busy". A rename succeeds and the running process finishes normally. |
| The whole upgrade is quick | Discovery 0.23 s, download 0.60 s, and check, test run and swap 0.04 s, on a fast connection. |
| The first query after an upgrade is uncertified | 0.9.0 to 0.10.0 answers `unknown` with reason `no-index-state` until `map` runs. |

## What leading tools do

| Tool | Finds the newest version from | Checks | Swap and recovery | Worth copying |
| --- | --- | --- | --- | --- |
| [yt-dlp](https://raw.githubusercontent.com/yt-dlp/yt-dlp/master/yt_dlp/update.py) | GitHub only | Checksum from the same release | Keeps `.old`, restores it on failure | Warns when the build is over 90 days old, with no network call |
| [pixi](https://raw.githubusercontent.com/prefix-dev/pixi/main/crates/pixi_cli/src/self_update.rs) | GitHub only, from the `releases/latest` redirect | None in the updater | Replace in place | Avoids the API and its rate limit |
| [uv](https://raw.githubusercontent.com/astral-sh/uv/main/crates/uv/src/commands/self_update.rs) | Its own mirror, GitHub as fallback | Checksums | Re-runs the installer | Refuses when another package manager owns the install, and names the right command |
| [mise](https://raw.githubusercontent.com/jdx/mise/main/src/cli/self_update.rs) | Its own host | Signature and Sigstore | Replace in place, with retries | Checks that it can write before it downloads |
| [bun](https://raw.githubusercontent.com/oven-sh/bun/main/src/runtime/cli/upgrade_command.rs) | GitHub API | Digest from the API | Restores on failure (Windows) | Runs the new binary and compares its version before the swap |
| [deno](https://raw.githubusercontent.com/denoland/deno/main/cli/tools/upgrade.rs) | Its own host | Optional checksum | Delete, then rename | Runs the new binary before the swap |
| [GitHub CLI](https://raw.githubusercontent.com/cli/cli/trunk/internal/update/update.go) | GitHub API | Not applicable; it only notifies | Not applicable | Notices only in a terminal, never in CI, at most once a day |

None of these has a rollback flag. We can add one cheaply, because the previous binary is already
on disk.

## Release pipeline first

1. **Publish last.** Create the release as a draft, upload every file, then publish. This closes
   the window in which "latest" is incomplete. A platform that fails to build then blocks the
   release instead of leaving a hole in it.
2. **Then turn on [immutable releases](https://raw.githubusercontent.com/github/docs/main/content/code-security/concepts/supply-chain-security/immutable-releases.md)**
   in the repository settings. After publication nobody can swap a file, which is what makes a
   checksum from the same release worth something. The order matters: today's workflow uploads after
   publishing, and an immutable release would reject that.
3. **Build Linux for an older glibc and add Arm Linux.** Measure the 15% cost properly before
   switching the existing asset. Link the C runtime into the Windows binary
   (`-C target-feature=+crt-static`), so that it starts on a clean machine.
4. **Attach the attestation bundle** of each binary, so provenance can be checked without a GitHub
   login.

## Installer

Attach `install.sh` and `install.ps1` to each release, so installing becomes one line on GitHub
alone:

```sh
curl -fsSL https://github.com/H3xas/devscout-rs/releases/latest/download/install.sh | sh
```

[cargo-dist](https://raw.githubusercontent.com/axodotdev/cargo-dist/main/book/src/install.md)
installs itself the same way. The scripts do what the blocks in [Install](../install.md) do, and add
what a block cannot:

| Behaviour | Why |
| --- | --- |
| Carry their own release's version and checksums | A release published halfway through an install cannot mix two versions |
| Everything inside functions, with one call on the last line | A script cut off mid-download runs nothing |
| Detect the platform and glibc version; if nothing fits, stop and print the cargo command | deno's script guesses x86-64 Linux instead |
| Stop when no checksum tool exists | uv's script skips the check |
| Install into the user's directory, never with `sudo` | A root-owned copy [cannot be upgraded later](https://github.com/multica-ai/multica/issues/11417) by the user |
| Print the `PATH` line rather than edit a shell profile | Users [object](https://github.com/anomalyco/opencode/issues/65865) to edits they were not asked about |
| List every other copy on `PATH` | A stale copy from cargo [shadowed uv](https://github.com/astral-sh/uv/issues/6774) after an upgrade |

The blocks stay on the page for companies that do not allow piping a script to a shell. CI should run
the documented blocks on Linux, macOS and Windows, so that the page cannot drift from what works.

## The upgrade command

```text
devscout upgrade                    install the newest release
devscout upgrade 0.9.0              install that release, older or newer
devscout upgrade --check            say whether a newer release exists, change nothing
devscout upgrade --rollback         put the previous binary back
devscout upgrade --from-file FILE   install a file you already have, for hosts without access
```

There are no prompts: typing the command is the consent, and it has to work in scripts. A plain
`upgrade` never moves to an older version. `--json` gives scripts a stable answer, and the exit
statuses stay the four the binary already has.

A normal run prints:

```text
$ devscout upgrade
devscout 0.10.0 -> 0.11.0
  downloaded   17 MB
  checksum     ok
  provenance   not checked (gh not installed)
  test run     ok
upgraded. previous version kept: devscout upgrade --rollback
next: run `devscout map` in each repository (3 registered)
what changed: https://github.com/H3xas/devscout-rs/releases/tag/v0.11.0
```

### Steps

| Stage | What happens | If it fails |
| --- | --- | --- |
| `resolve` | Find the running binary. If cargo installed it, print `cargo install devscout-rs --locked` and stop. Check that the directory is writable. | Nothing was downloaded |
| `discover` | Read the version from the `releases/latest` redirect. No API call, so no token and no rate limit of 60 requests an hour shared by a whole office. | Nothing was downloaded |
| `download` | Fetch the binary and its `.sha256` into the install directory, under a temporary name | Temporary file removed |
| `checksum` | Compare. A missing or malformed checksum is a failure, never a warning. | Temporary file removed |
| `provenance` | If `gh` is installed, run `gh attestation verify`. A bad result stops the upgrade; `--require-provenance` makes an unavailable check stop it too. | Temporary file removed |
| `test-run` | Run the new file with `--version` and require the expected answer. Catches a wrong glibc, a wrong architecture and a blocked file. | Temporary file removed |
| `replace` | Keep the current binary as the previous one, then rename the new one into place. Windows renames the running file aside first and retries while antivirus holds it. | Previous binary restored |
| `confirm` | Run the installed binary once more | Previous binary restored |

The `checksum` rule comes from a real failure. GitHub answered yt-dlp with an HTML error page and
status 200; the updater found no hash in it, skipped the check and
[destroyed the installed binary](https://github.com/yt-dlp/yt-dlp/issues/17550). The blocks in
[Install](../install.md) were tested against the same answer and keep the old version.

The binary stays at one path. The agent hooks call devscout by its absolute path, so a layout with
one directory per version would leave them pointing at a deleted file. That path handling is being
changed separately; this design works with or without the change.

### Downloading with curl

Run the system's `curl` rather than link an HTTP library, with PowerShell as the fallback on
Windows. The Rust compiler's own
[bootstrap](https://raw.githubusercontent.com/rust-lang/rust/main/src/bootstrap/src/core/download.rs)
does exactly this.

| Option | New crates | Size | Fits `deny.toml` |
| --- | --- | --- | --- |
| `curl` | 0 | 0 | Yes |
| `ureq` with rustls | about 20 to 34, by feature set | +4.0 MB (23%) | No: ISC, BSD-3-Clause, CDLA-Permissive-2.0 |
| `ureq` with the system TLS | about 30 | +0.6 MB | Yes, but Linux then needs OpenSSL 3 installed to start at all |
| `self_update` | about 115 to 128, by version | Not measured | No |

A company reviewing devscout can then confirm that the binary contains no network code, which is a
stronger statement than a promise not to use it. The cost is that a minimal container without `curl`
has to use `--from-file`.

### Companies

- `HTTPS_PROXY` and the system's certificates apply, because `curl` already honours them.
- `SCOUT_RELEASES_URL` points at an internal mirror with the same file layout.
- `SCOUT_NO_UPGRADE=1` turns the command off, for managed machines and distribution packages. It
  prints who to ask instead.

### Telling users about new versions

No background check. `upgrade --check` asks when the user asks. `devscout stats` can add one line
when the build is more than 90 days old, worked out from the build date with no network call, as
yt-dlp does.

## The failure report

### What it contains

Every field is a fixed code, a number, a version or a yes/no answer.

| Field | Example | Why it is needed |
| --- | --- | --- |
| `code` | `UPG_REPLACE_DENIED` | Finds duplicates |
| `stage` | `replace` | bun printed the same message for [a space in the path](https://github.com/oven-sh/bun/issues/12872) and for [antivirus](https://github.com/oven-sh/bun/issues/26825) |
| `from`, `to` | `0.10.0`, `0.11.0` | |
| `target` | `x86_64-unknown-linux-gnu` | |
| `os`, `libc` | `linux 6.8`, `glibc 2.35` | Numbers only. A full kernel string can name a company. |
| `os_error` | `PermissionDenied/13` | |
| `location` | `install_dir`, `temp_dir` | deno reporters had to work out [which one it was](https://github.com/denoland/deno/issues/31995) |
| `dir_writable`, `path_has_space`, `path_non_ascii` | `no`, `no`, `no` | |
| `install_method` | `release`, `cargo`, `unknown` | uv's maintainers [had to ask](https://github.com/astral-sh/uv/issues/12816) |
| `copies_on_path`, `running_is_first` | `2`, `no` | uv's maintainers [had to ask](https://github.com/astral-sh/uv/issues/6774) |
| `http_status`, `network_error` | `403`, `untrusted_issuer` | Company TLS inspection shows up here |
| `proxy_set`, `custom_ca_set`, `mirror_set` | `yes`, `no`, `no` | Whether, never what |
| `checksum`, `provenance` | `match`, `not_checked` | |
| `old_binary_intact` | `yes` | |

### What it never contains

Source code, symbol names, file, repository or organisation names, any path, user name, host name,
IP address, URL, proxy or mirror value, token, environment variable value, command line, raw error
text, panic text, backtrace, or a hash of any of these. A hash of a user or repository name is not
anonymous: anyone can hash likely names and compare.

Two rules keep this true as the code changes:

- **The report type has no text field.** Each field is an enum, a boolean, a number or a parsed
  version, so a path cannot be put in by mistake. Cleaning free text with patterns is the approach
  that leaks: Flutter's crash reporter
  [published error text with paths](https://github.com/flutter/flutter/issues/53140).
- **A test plants secrets and looks for them.** It runs a failing upgrade with a marked user name,
  directory, proxy, mirror and token, and fails if any marker reaches the report.

The full error, with paths, is still printed to the user's own terminal. Only the report is
restricted.

### What the user sees

When the cause is known, the message says how to fix it and does not suggest an issue: no write
permission, a proxy or certificate problem, no binary for this platform, or an install that cargo
owns.

When it is not known:

```text
error: devscout 0.11.0 did not pass its test run (UPG_TEST_RUN_FAILED)
devscout 0.10.0 is unchanged and still works.

report saved: ~/.claude/scout/reports/upgrade-2026-12-23.txt
already reported? https://github.com/H3xas/devscout-rs/issues?q=UPG_TEST_RUN_FAILED

This is the whole report:
  code            UPG_TEST_RUN_FAILED
  stage           test-run
  from, to        0.10.0, 0.11.0
  target          x86_64-unknown-linux-gnu
  os, libc        linux 5.4, glibc 2.31
  install_method  release
  checksum        match

Open a new PUBLIC issue in your browser with this text filled in?
Nothing is posted until you press Submit on GitHub. [y/N]
```

| Where it runs | Behaviour |
| --- | --- |
| A terminal | As above. Enter means no. |
| A terminal with no browser, such as SSH | Prints the link instead of opening it |
| CI, a script or a coding agent (no terminal) | Prints the code and the file path, and says a person must review it before posting. No link, no prompt, no flag to override this. |
| `SCOUT_NO_REPORT=1` | Saves the file only |

### Why not create the issue with gh

| Reason | Detail |
| --- | --- |
| It adds almost nothing | The report fits in a link, and a link opens on any machine. `gh` helps only someone who has a personal GitHub login and cannot open a link anywhere. |
| Many company accounts cannot use it | GitHub's managed enterprise accounts [cannot open issues outside their enterprise](https://raw.githubusercontent.com/github/docs/main/content/admin/managing-iam/understanding-iam-for-enterprises/abilities-and-restrictions-of-managed-user-accounts.md). For them the saved file is the only thing that helps. |
| It can go to the wrong server | With only a company GitHub server configured, `gh` [aims there](https://raw.githubusercontent.com/cli/go-gh/trunk/pkg/auth/auth.go). |
| It cannot be undone | Only a repository admin [can delete an issue](https://raw.githubusercontent.com/github/docs/main/content/issues/tracking-your-work-with-issues/administering-issues/deleting-an-issue.md). |
| It gives an agent a publish button | `gh issue create` with a title and a body posts [with no prompt](https://raw.githubusercontent.com/cli/cli/trunk/pkg/cmd/issue/create/create.go). A user has [reported](https://github.com/anthropics/claude-code/issues/13797) a coding agent posting private project details to a public repository this way. That is one user's account; the project did not confirm it. |

The best argument for it is that a small project suffers from too few reports, not too many, and a
report with no text fields is safe to post. If users ask, add it as an explicit flag that works only
in a terminal, always targets `github.com`, shows the same preview and has no `--yes`.

## Order of work

1. Release pipeline: publish last, then immutable releases, then the wider Linux builds.
2. `install.sh` and `install.ps1`.
3. `devscout upgrade` together with the failure report, because they share the same codes.

People on 0.10.0 or earlier have to run the install block once more, since their version has no
`upgrade` command.

## Not verified

- The macOS and Windows steps were run on Linux: the macOS block with the real macOS file, and the
  Windows block in PowerShell 7. Neither has run on its own system.
- The static Windows runtime setting was not built.
- How `curl` handles company certificates on each system was not tested.
- On Windows the swap is two renames, so for a moment there is no `devscout.exe`. A hook that fires
  then would fail once.
- Whether GitHub limits the `releases/latest` redirect. No published limit was found.
