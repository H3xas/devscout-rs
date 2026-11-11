import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(TOOLS))


class RepositoryTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="preflight-selftest-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root / "repo with spaces"
        self.repo.mkdir()
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                        GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                        GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid")
        self.git("init", "-q")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo, env=self.env, stderr=subprocess.PIPE).decode()

    def write(self, name, content):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        return path

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qsm", "Fixture source")
        return self.git("rev-parse", "HEAD").strip()

    def rust_fixture(self, content):
        self.write("Cargo.toml", '[package]\nname="widget"\nversion="0.1.0"\nedition="2021"\n')
        self.write("src/lib.rs", content)
        self.write("clippy.toml", "too-many-lines-threshold=100\ncognitive-complexity-threshold=25\n")
        self.write("tools/size-ratchet.toml", "[allow_counts]\ntoo_many_lines=0\ncognitive_complexity=0\n[file_ceilings]\n")
        self.git("add", "-A")
        env = dict(self.env, RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="", RUSTFLAGS="",
                   CARGO_TARGET_DIR=str(self.root / "target"), CARGO_NET_OFFLINE="true")
        result = subprocess.run(["cargo", "+1.97.1", "generate-lockfile", "--offline"], cwd=self.repo,
                                env=env, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.compiler_env = env
        return self.commit()

    def compiler(self, shipped=False):
        command = ["cargo", "+1.97.1", "clippy", "--lib", "--locked", "--message-format=json"]
        if not shipped:
            command += ["--", "--cap-lints", "warn"]
        result = subprocess.run(command, cwd=self.repo, env=self.compiler_env, capture_output=True)
        return result


def warning(root, name="first", lint="clippy::type_complexity", text="simplify this type", source="src/lib.rs"):
    data = (root / source).read_bytes()
    start = data.index(name.encode())
    return {"reason": "compiler-message", "package_id": f"path+file://{root}#widget@0.1.0",
            "manifest_path": str(root / "Cargo.toml"),
            "target": {"name": "widget", "kind": ["lib"], "src_path": str(root / source),
                       "edition": "2021", "test": True, "doctest": True},
            "message": {"level": "warning", "code": {"code": lint}, "message": text,
                        "spans": [{"is_primary": True, "file_name": source, "byte_start": start,
                                   "byte_end": start + len(name.encode()), "line_start": 1,
                                   "column_start": 1, "expansion": None}], "children": []}}


def stream(*messages):
    return ("".join(json.dumps(m) + "\n" for m in (*messages, {"reason": "build-finished", "success": True}))).encode()
