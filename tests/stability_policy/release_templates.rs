pub(super) const SCRIPT_0: &str =
    r###"cargo build --release --locked --target ${{ matrix.target }}"###;

pub(super) const BINDING: &str = r###"set -euo pipefail
BIN_NAME="devscout${{ matrix.ext }}"
ASSET_NAME="devscout-${{ matrix.os_name }}-${{ matrix.arch }}${{ matrix.ext }}"
SRC="target/${{ matrix.target }}/release/${BIN_NAME}"
cp "$SRC" "$ASSET_NAME"
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "$ASSET_NAME" > "$ASSET_NAME.sha256"
else
  shasum -a 256 "$ASSET_NAME" > "$ASSET_NAME.sha256"
fi
echo "ASSET_NAME=$ASSET_NAME" >> "$GITHUB_ENV""###;

pub(super) const SCRIPT_2: &str = r###"set -euo pipefail
cosign sign-blob --yes --bundle "$ASSET_NAME.sigstore.json" "$ASSET_NAME""###;

pub(super) const NOTES_CHECK: &str = r###"set -euo pipefail
if [[ "$GITHUB_REF_TYPE" != tag ]]; then
  echo "Release notes require a tag ref: $GITHUB_REF_NAME" >&2
  exit 1
fi
notes_file=$(python3 tools/check-release-notes.py "$GITHUB_REF_NAME")
printf 'path=%s\n' "$notes_file" >> "$GITHUB_OUTPUT""###;

pub(super) const CI_CHECK: &str = "bash tools/require-passed-ci.sh";

pub(super) const NOTES_SYNC: &str =
    r###"bash tools/sync-release-notes.sh "$GITHUB_REF_NAME" "$RELEASE_NOTES_PATH""###;

pub(super) const SCRIPT_4: &str = r###"cargo install cargo-cyclonedx --locked"###;

pub(super) const SCRIPT_5: &str = r###"set -euo pipefail
cargo cyclonedx --format json
# cargo-cyclonedx names its output after the package; normalize it
# to a fixed, predictable release-asset name rather than assuming
# one exact upstream filename.
sbom_file=$(find . -maxdepth 2 \( -name '*.cdx.json' -o -name 'bom.json' \) -print -quit)
if [ -z "$sbom_file" ]; then
  echo "::error::cargo cyclonedx did not produce an SBOM file where expected"
  exit 1
fi
cp "$sbom_file" devscout-sbom.cdx.json"###;

pub(super) const SCRIPT_6: &str = r###"set -euo pipefail
tag_version="${GITHUB_REF_NAME#v}"
matrix_version=$(python3 -c 'import json; print(json.load(open("docs/reference/support-matrix.json"))["version"])')
if [ "$matrix_version" != "$tag_version" ]; then
  echo "::error::support-matrix.json states version $matrix_version, and the tag is $GITHUB_REF_NAME"
  exit 1
fi"###;

pub(super) const SCRIPT_7: &str = r###"cargo publish --dry-run --locked"###;

pub(super) const SCRIPT_8: &str = r###"cargo publish --locked"###;

pub(super) const NONPUBLISHING: &[&str] =
    &[SCRIPT_0, SCRIPT_2, SCRIPT_4, SCRIPT_5, SCRIPT_6, SCRIPT_7];
