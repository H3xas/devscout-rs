# Install

The crate is named `devscout-rs`; the command it installs is `devscout`.

## Which way to install

| Your machine | Install with |
| --- | --- |
| Linux x86-64 with glibc 2.34 or later (Ubuntu 22.04, Debian 12, RHEL 9, or newer) | [Release binary](#linux) |
| macOS 11 or later on Apple silicon | [Release binary](#macos) |
| Windows x86-64 | [Release binary](#windows) |
| Anything else: older Linux, Alpine, Linux on Arm, Intel Mac | [cargo](#with-cargo) |

`ldd --version` prints the glibc version. On glibc older than 2.39 the release binary runs, but the
loader prints a ``weak version `GLIBC_2.39' not found`` line on each start.

## Release binary

Each block downloads the newest release, checks its checksum, runs it once, and only then puts it in
place as `devscout`. If any step fails, the copy you already have stays as it was. Nothing needs
`sudo`. Running the same block again later [upgrades](guides/upgrading.md#replace-the-binary) it.

Use one way of installing per machine. With two copies, the older one can come first on your `PATH`.

For a specific version, replace `latest/download` in the URL with `download/v<version>`.

### Linux

```sh
(
  set -e
  asset=devscout-linux-x86_64
  base=https://github.com/H3xas/devscout-rs/releases/latest/download
  cd "$(mktemp -d)"
  curl -fsSLO "$base/$asset"
  curl -fsSLO "$base/$asset.sha256"
  sha256sum -c "$asset.sha256"
  mkdir -p ~/.local/bin
  install -m 755 "$asset" ~/.local/bin/devscout.new
  ~/.local/bin/devscout.new --version
  mv -f ~/.local/bin/devscout.new ~/.local/bin/devscout
)
```

### macOS

```sh
(
  set -e
  asset=devscout-macos-aarch64
  base=https://github.com/H3xas/devscout-rs/releases/latest/download
  cd "$(mktemp -d)"
  curl -fsSLO "$base/$asset"
  curl -fsSLO "$base/$asset.sha256"
  shasum -a 256 -c "$asset.sha256"
  mkdir -p ~/.local/bin
  install -m 755 "$asset" ~/.local/bin/devscout.new
  ~/.local/bin/devscout.new --version
  mv -f ~/.local/bin/devscout.new ~/.local/bin/devscout
)
```

### Windows

In PowerShell:

```powershell
& {
  $ErrorActionPreference = "Stop"
  $asset = "devscout-windows-x86_64.exe"
  $base = "https://github.com/H3xas/devscout-rs/releases/latest/download"
  $dir = "$env:LOCALAPPDATA\Programs\devscout"
  $new = "$env:TEMP\$asset"
  Invoke-WebRequest "$base/$asset" -OutFile $new -UseBasicParsing
  Invoke-WebRequest "$base/$asset.sha256" -OutFile "$new.sha256" -UseBasicParsing
  $want = (Get-Content "$new.sha256").Split(" ")[0]
  if ((Get-FileHash $new -Algorithm SHA256).Hash -ne $want) { throw "checksum mismatch" }
  & $new --version
  if ($LASTEXITCODE -ne 0) { throw "the new version does not start on this machine" }
  New-Item -ItemType Directory -Force $dir | Out-Null
  if (Test-Path "$dir\devscout.exe") {
    Move-Item -Force "$dir\devscout.exe" "$dir\devscout.old.exe"
  }
  Move-Item $new "$dir\devscout.exe"
}
```

## Check that it works

Open a new terminal and run:

```sh
devscout --version
```

Once it prints the version you installed, index a repository as the
[quickstart](../README.md#quickstart) shows.

### If the command is not found

The install directory is not on your `PATH` yet. Run the line for your shell once, then open a new
terminal.

zsh, the macOS default:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
```

bash:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
```

fish:

```sh
fish_add_path ~/.local/bin
```

On Windows, open *Edit environment variables for your account*, select `Path`, and add
`%LOCALAPPDATA%\Programs\devscout`.

### If Windows reports that VCRUNTIME140.dll was not found

Install the x64 [Microsoft Visual C++ Redistributable](https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist),
which the Windows binary needs, and run the install block again.

### If it prints another version

An older copy comes first on your `PATH`. `which -a devscout` (`where.exe devscout` on Windows)
lists every copy. Keep one and delete the others.

## With cargo

```sh
cargo install devscout-rs --locked
```

This compiles the release from crates.io, so it needs Rust 1.90 or later and a C compiler. A version
can reach crates.io later than the releases page.

## Without direct internet access

Download the binary and its `.sha256` file for your platform on a machine that has access,
[verify them](#verify-a-download), and copy the binary across. Name it `devscout`
(`devscout.exe` on Windows), make it executable on Linux and macOS (`chmod +x devscout`), and put it
in a directory on your `PATH`. Indexing and queries need no network at all.

Behind a proxy, `curl` reads `HTTPS_PROXY`. The downloads start at `github.com` and redirect to a
host under `githubusercontent.com`, so an allow-list needs both.

## From source

```sh
git clone https://github.com/H3xas/devscout-rs.git
cd devscout-rs
cargo build --release --locked
# binary at ./target/release/devscout
```

## Uninstall

1. If `init` installed the agent hooks,
   [remove them](guides/agent-hooks.md#remove-the-hooks) first. They call the binary by its path.
2. Delete the binary, the way you installed it.

   Linux and macOS:

   ```sh
   rm ~/.local/bin/devscout
   ```

   Windows:

   ```powershell
   Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\devscout"
   ```

   cargo:

   ```sh
   cargo uninstall devscout-rs
   ```

3. [Storage](reference/storage.md) lists the index and the other files devscout wrote, if you want to
   delete those too.

## Release files

Releases are cut by pushing a `v*` tag, which builds and attaches these files to the
[releases page](https://github.com/H3xas/devscout-rs/releases):

| File | What it is |
| --- | --- |
| `devscout-linux-x86_64` | Linux binary (x86-64) |
| `devscout-macos-aarch64` | macOS binary (Apple silicon) |
| `devscout-windows-x86_64.exe` | Windows binary (x86-64) |
| `<asset>.sha256` | The checksum of each binary, one per binary |
| `<asset>.sigstore.json` | The keyless Sigstore signature bundle of each binary, one per binary |
| `devscout-sbom.cdx.json` | A CycloneDX SBOM covering the full dependency graph |

Each release binary is keylessly signed (Sigstore/cosign) and carries a GitHub build-provenance
attestation.

## Verify a download

The install blocks above check the checksum, which catches a damaged download. The signature and
the build provenance also prove who built the file. Each step below uses the binary's own name in
place of `<asset>`, for example `devscout-linux-x86_64`.

1. **Checksum.** Compare the binary against its `.sha256` file:

   ```sh
   sha256sum -c <asset>.sha256        # Linux
   shasum -a 256 -c <asset>.sha256    # macOS
   ```

   On Windows, compare the output of `Get-FileHash <asset> -Algorithm SHA256` with the hash in
   `<asset>.sha256`.

2. **Signature.** Verify the keyless signature with [cosign](https://docs.sigstore.dev/):

   ```sh
   cosign verify-blob --bundle <asset>.sigstore.json \
     --certificate-identity-regexp 'https://github.com/H3xas/devscout-rs/.*' \
     --certificate-oidc-issuer https://token.actions.githubusercontent.com \
     <asset>
   ```

3. **Build provenance.** Verify that the binary was built by this repository's release workflow
   with the [GitHub CLI](https://cli.github.com/):

   ```sh
   gh attestation verify <asset> --repo H3xas/devscout-rs
   ```

The SBOM, `devscout-sbom.cdx.json`, lists every dependency the release was built from.

[RELEASING.md](../RELEASING.md) describes the maintainer side of a release.
