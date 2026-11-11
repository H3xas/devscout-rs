"""Select and verify the qualified policy compiler independently of the candidate."""

import os
from pathlib import Path
import re
import tomllib

from preflight_input import Refusal, Violation


PIN = {
    "version": 1,
    "toolchain": "1.97.1",
    "rustc_commit": "8bab26f4f68e0e26f0bb7960be334d5b520ea452",
    "cargo": "cargo 1.97.1 (c980f4866 2026-06-30)",
    "clippy": "clippy 0.1.97 (8bab26f4f6 2026-07-14)",
    "rustfmt": "rustfmt 1.9.0-stable (8bab26f4f6 2026-07-14)",
}


def declaration(tree):
    path = tree / "tools/preflight-toolchain.toml"
    if not path.exists():
        return None
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as error:
        raise Refusal(f"producer declaration: {error}") from None


class Producer:
    def __init__(self, runner, base_tree, candidate):
        base, head = declaration(base_tree), declaration(candidate)
        if base is not None and base != PIN:
            raise Refusal("base producer declaration is unsupported; qualify it in separate policy work")
        if head is not None and head != PIN:
            raise Violation("producer declaration: policy-review-required; restore the qualified producer or obtain separate target-policy review")
        self.runner = runner
        self.env = dict(os.environ)
        for key in list(self.env):
            if (key.startswith("GIT_") or key.startswith("CARGO_TARGET_") or key.startswith("CARGO_PROFILE_")
                    or key in ("RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC", "RUSTDOC", "CARGO_ENCODED_RUSTFLAGS",
                               "CARGO_BUILD_RUSTFLAGS", "CARGO_BUILD_RUSTC", "CARGO_BUILD_TARGET",
                               "CLIPPY_CONF_DIR", "RUSTC_BOOTSTRAP", "CARGO_ENCODED_RUSTDOCFLAGS")):
                self.env.pop(key)
        self.env.update(RUSTUP_TOOLCHAIN=PIN["toolchain"], RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="",
                        RUSTFLAGS="", CARGO_ENCODED_RUSTFLAGS="", CARGO_BUILD_RUSTFLAGS="",
                        CARGO_TERM_COLOR="never")
        bins = {}
        for tool in ("cargo", "rustc", "cargo-clippy", "clippy-driver", "rustfmt"):
            raw = runner.run(["rustup", "which", "--toolchain", PIN["toolchain"], tool],
                             f"qualified producer: install Rust {PIN['toolchain']} with clippy and rustfmt",
                             env=self.env).decode().strip()
            path = Path(raw).resolve(strict=True)
            if (path.name != tool or path.parent.name != "bin" or path.parent.parent.parent.name != "toolchains"
                    or not path.parent.parent.name.startswith(PIN["toolchain"] + "-")):
                raise Refusal(f"qualified producer: {tool} is not in the selected canonical rustup toolchain")
            bins[tool] = path
        if len({p.parent for p in bins.values()}) != 1:
            raise Refusal("qualified producer: binaries belong to different toolchains")
        self.directory = bins["cargo"].parent
        self.env["PATH"] = str(self.directory) + os.pathsep + self.env.get("PATH", "")
        rustc = runner.run([str(bins["rustc"]), "-Vv"], "rustc qualification", env=self.env).decode()
        if f"commit-hash: {PIN['rustc_commit']}\n" not in rustc or f"release: {PIN['toolchain']}\n" not in rustc:
            raise Refusal("qualified producer: rustc version/commit mismatch")
        for tool, field in (("cargo", "cargo"), ("cargo-clippy", "clippy"), ("clippy-driver", "clippy"), ("rustfmt", "rustfmt")):
            actual = runner.run([str(bins[tool]), "--version"], f"{tool} qualification", env=self.env).decode().strip()
            if actual != PIN[field]:
                raise Refusal(f"qualified producer: {tool} version mismatch: {actual}")
        self.cargo = str(bins["cargo"])
        self.rustc = str(bins["rustc"])
        self.driver = str(bins["clippy-driver"])
        print(f"producer: Rust {PIN['toolchain']} commit {PIN['rustc_commit']}; {PIN['clippy']}; host invocation, default features")

    def environment(self, target):
        return dict(self.env, CARGO_TARGET_DIR=str(target))

    def lint_vocabulary(self):
        text = self.runner.run([self.driver, "-W", "help"], "lint vocabulary", env=self.env).decode()
        names = set()
        groups = {}
        for line in text.splitlines():
            match = re.match(r"\s+([a-z][a-z0-9_-]*(?:::[a-z0-9_-]+)?)\s+(.+)$", line)
            if match:
                name = match[1].replace("-", "_")
                names.add(name)
                members = match[2].replace("-", "_").split(", ")
                if all(re.fullmatch(r"[a-z][a-z0-9_]*(?:::[a-z0-9_]+)?", p) for p in members):
                    groups[name] = frozenset(members)
        if "clippy::cognitive_complexity" not in names or "warnings" not in names:
            raise Refusal("qualified producer: unreadable lint vocabulary")
        return {name: groups.get(name, frozenset((name,))) for name in names}
