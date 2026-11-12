import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import test_temp
import time


DEPENDENCIES = {
    "check-dco-selftest.sh": ["tools/check-dco.sh", ".claude/hooks/comment-hygiene.py"],
    "check-docs-hygiene-selftest.sh": ["tools/check-docs-hygiene.sh", "tools/check-markdown-links.py"],
    "check-support-matrix-since-selftest.sh": ["tools/check-support-matrix-since.sh"],
    "check-clippy-baseline-selftest.sh": ["tools/check-clippy-baseline.sh", "tools/clippy-baseline-compare.py"],
}
HELPERS = ["tools/selftest-git-environment.sh", "tools/selftest-git-isolation.py",
           "tools/test-temp.sh", "tools/test_temp.py"]
SENTINEL = "SELFTEST_LOCAL_SENTINEL"
BOUNDARY_EXIT = 86


def run(command, *, cwd, env, timeout=20):
    process = subprocess.Popen(command, cwd=cwd, env=env, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, start_new_session=True)
    try:
        output, _ = process.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        output, _ = process.communicate(timeout=5)
        raise AssertionError(f"timeout after {timeout}s: {command}\n{output.decode(errors='replace')}") from None
    return process.returncode, output.decode(errors="replace")


def manifest(root):
    result = {}
    for path in [root, *sorted(root.rglob("*"))]:
        mode = path.lstat().st_mode
        key = str(path.relative_to(root))
        if stat.S_ISLNK(mode):
            content = os.readlink(path)
        elif stat.S_ISREG(mode):
            content = hashlib.sha256(path.read_bytes()).hexdigest()
        elif stat.S_ISDIR(mode):
            content = None
        else:
            raise AssertionError(f"unexpected decoy file type: {path}")
        result[key] = (mode, content)
    return result


def selected_git(env, clippy):
    if clippy and sys.platform == "darwin":
        return subprocess.check_output(["xcrun", "--find", "git"], env=env, text=True).strip()
    git = shutil.which("git", path=env["PATH"])
    if git is None:
        raise AssertionError("git unavailable")
    return git


class Isolation:
    def __init__(self, entrypoint, shell="sh"):
        self.entrypoint = Path(entrypoint).resolve()
        self.name = self.entrypoint.name
        if self.name not in DEPENDENCIES:
            raise AssertionError(f"unknown self-test: {self.name}")
        self.shell = shutil.which(shell)
        if self.shell is None:
            raise AssertionError(f"shell unavailable: {shell}")
        self.git = selected_git({k: v for k, v in os.environ.items() if not k.startswith("GIT_")},
                                "clippy" in self.name)
        self.names = subprocess.check_output([self.git, "rev-parse", "--local-env-vars"], text=True).splitlines()
        if not self.names or any(re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", n) is None for n in self.names):
            raise AssertionError("unreadable git rev-parse --local-env-vars")
        self.temp = test_temp.TemporaryDirectory(prefix="git-isolation-")
        self.root = Path(self.temp.name).resolve()
        self.tree = self.root / "copy [tree] ü"
        self.tree.mkdir()
        source = self.entrypoint.parent.parent
        for name in ["tools/" + self.name, *DEPENDENCIES[self.name], *HELPERS]:
            src = source / name
            if not src.exists() and name in HELPERS:
                continue
            dst = self.tree / name
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
        self.env = {k: v for k, v in os.environ.items() if k not in self.names and k != SENTINEL}
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                        SELFTEST_GIT_ISOLATION_CHILD="1")
        self.env["HOME"] = str(self.root / "home")
        Path(self.env["HOME"]).mkdir()
        self.decoy = self.root / "decoy [repo] ü"
        self.decoy.mkdir()
        self.git_command("init", "-q")
        self.git_command("config", "user.name", "Fixture")
        self.git_command("config", "user.email", "fixture@example.invalid")
        self.git_command("config", "commit.gpgsign", "false")
        (self.decoy / "tracked").write_text("committed\n")
        self.git_command("add", ".")
        self.git_command("commit", "-qm", "Fixture baseline")
        (self.decoy / "tracked").write_text("staged\n")
        self.git_command("add", ".")
        (self.decoy / "tracked").write_text("unstaged\n")
        (self.decoy / "untracked ü").write_text("untouched\n")
        self.seeds = self.root / "separate [metadata] ü"
        self.seeds.mkdir()
        shutil.copytree(self.decoy / ".git", self.seeds / "common")
        shutil.copytree(self.decoy / ".git/objects", self.seeds / "objects")
        shutil.copyfile(self.decoy / ".git/index", self.seeds / "index")
        (self.seeds / "config").write_text("[selftest]\n\tsentinel = preserved\n")
        (self.seeds / "grafts").write_text("")
        (self.seeds / "shallow").write_text("")
        self.before = self.snapshot()
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.log = self.root / "calls.jsonl"
        self.setup_log = self.root / "fixture-created"
        self.wrapper("git", self.git_wrapper())
        self.wrapper("python3", self.python_wrapper())
        self.wrapper("mktemp", "from pathlib import Path\nPath(os.environ['ISOLATION_SETUP']).touch()\n"
                     f"os.execv({shutil.which('mktemp')!r}, ['mktemp', *sys.argv[1:]])\n")
        if sys.platform == "darwin":
            self.wrapper("xcrun", "if sys.argv[1:] != ['--find', 'git']: sys.exit(91)\n"
                         f"print({str(self.bin / 'git')!r})\n")
        self.instrumented = dict(self.env, PATH=str(self.bin) + os.pathsep + self.env["PATH"],
                                 ISOLATION_LOG=str(self.log), ISOLATION_SETUP=str(self.setup_log),
                                 ISOLATION_NAMES=json.dumps([*self.names, SENTINEL]))

    def close(self):
        self.temp.cleanup()

    def git_command(self, *args):
        status, output = run([self.git, *args], cwd=self.decoy, env=self.env)
        if status:
            raise AssertionError(f"decoy setup failed: {args}: {output}")
        return output

    def snapshot(self):
        return manifest(self.decoy), manifest(self.seeds)

    def unchanged(self):
        if self.snapshot() != self.before:
            raise AssertionError("decoy config, index, refs, objects or worktree changed")

    def wrapper(self, name, body):
        path = self.bin / name
        path.write_text(f"#!{sys.executable}\nimport json, os, sys\n" + body)
        path.chmod(0o755)

    def git_wrapper(self):
        return f'''from pathlib import Path
args = sys.argv[1:]
discovery = args == ["rev-parse", "--local-env-vars"]
remaining = sorted(n for n in json.loads(os.environ["ISOLATION_NAMES"]) if n in os.environ)
with open(os.environ["ISOLATION_LOG"], "a") as log:
    log.write(json.dumps({{"kind": "discovery" if discovery else "git", "remaining": remaining}}) + "\\n")
if discovery:
    if os.environ.get("ISOLATION_FAILURE") == "1": sys.exit(73)
    sys.stdout.write({chr(10).join([*self.names, SENTINEL]) + chr(10)!r})
    sys.exit(0)
sys.exit({BOUNDARY_EXIT})
'''

    def python_wrapper(self):
        return f'''if len(sys.argv) > 2 and sys.argv[1] == "-":
    remaining = sorted(n for n in json.loads(os.environ["ISOLATION_NAMES"]) if n in os.environ)
    with open(os.environ["ISOLATION_LOG"], "a") as log:
        log.write(json.dumps({{"kind": "python", "remaining": remaining}}) + "\\n")
    sys.exit({BOUNDARY_EXIT})
os.execv({sys.executable!r}, [{sys.executable!r}, *sys.argv[1:]])
'''

    def values(self, relative=False):
        def path(p):
            return os.path.relpath(p, self.tree) if relative else str(p)
        values = {
            "GIT_DIR": path(self.decoy / ".git"), "GIT_WORK_TREE": path(self.decoy),
            "GIT_INDEX_FILE": path(self.seeds / "index"),
            "GIT_OBJECT_DIRECTORY": path(self.seeds / "objects"),
            "GIT_ALTERNATE_OBJECT_DIRECTORIES": path(self.decoy / ".git/objects"),
            "GIT_COMMON_DIR": path(self.seeds / "common"), "GIT_CONFIG": path(self.seeds / "config"),
            "GIT_GRAFT_FILE": path(self.seeds / "grafts"), "GIT_SHALLOW_FILE": path(self.seeds / "shallow"),
            "GIT_IMPLICIT_WORK_TREE": "0", "GIT_NO_REPLACE_OBJECTS": "1",
            "GIT_REPLACE_REF_BASE": "refs/selftest/", "GIT_PREFIX": "prefix/",
            "GIT_INTERNAL_SUPER_PREFIX": "prefix/", "GIT_CONFIG_COUNT": "1",
            "GIT_CONFIG_PARAMETERS": "'selftest.sentinel=preserved'", SENTINEL: "must be cleared",
        }
        return {name: values.get(name, "sentinel") for name in [*self.names, SENTINEL]}

    def invoke(self, values, *, failure=False):
        self.log.unlink(missing_ok=True)
        self.setup_log.unlink(missing_ok=True)
        env = dict(self.instrumented, **values)
        if "GIT_CONFIG_COUNT" in values:
            env.update(GIT_CONFIG_KEY_0="selftest.sentinel", GIT_CONFIG_VALUE_0="preserved")
        if failure:
            env["ISOLATION_FAILURE"] = "1"
        result = run([self.shell, str(self.tree / "tools" / self.name)], cwd=self.root, env=env)
        calls = [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []
        self.unchanged()
        return *result, calls

    def matrix(self):
        count = 0
        for relative in (False, True):
            values = self.values(relative)
            for label, seeded in [(name, {name: value}) for name, value in values.items()] + [("combined", values)]:
                status, output, calls = self.invoke(seeded)
                expected = "python" if "clippy" in self.name else "git"
                if (status != BOUNDARY_EXIT or len(calls) != 2 or calls[0]["kind"] != "discovery"
                        or calls[1]["kind"] != expected or calls[1]["remaining"]):
                    raise AssertionError(f"boundary {label} relative={relative}: exit {status}, calls={calls}\n{output}")
                count += 1
        print(f"{self.name}: isolation boundary {count} cases; {len(self.names)} Git names + dynamic sentinel; decoy unchanged", flush=True)

    def failures(self):
        for label, values in (("clean", {}), ("decoy", self.values())):
            status, output, calls = self.invoke(values, failure=True)
            if (status == 0 or calls != [{"kind": "discovery", "remaining": sorted(values)}]
                    or "git rev-parse --local-env-vars failed" not in output or self.setup_log.exists()
                    or any(s in output for s in ("all cases", "every case passed", "Ran ", "isolation boundary"))):
                raise AssertionError(f"discovery refusal {label}: exit {status}, calls={calls}\n{output}")
        print(f"{self.name}: discovery refusal clean/decoy; no fixture or later Git; decoy unchanged", flush=True)

    def internal_prefix_refusal(self):
        if "GIT_INTERNAL_SUPER_PREFIX" not in self.names:
            return
        env = dict(self.env, GIT_INTERNAL_SUPER_PREFIX="prefix/")
        status, output = run([self.shell, str(self.tree / "tools" / self.name)], cwd=self.root, env=env)
        self.unchanged()
        if status == 0 or "git rev-parse --local-env-vars failed" not in output:
            raise AssertionError(f"internal super-prefix discovery refusal: exit {status}\n{output}")
        print(f"{self.name}: installed Git refuses discovery with internal super-prefix; safe refusal", flush=True)

    def full(self):
        env = dict(self.env, **{k: v for k, v in self.values().items() if k != SENTINEL})
        # Git rejects --local-env-vars with even an empty internal super-prefix.
        env.pop("GIT_INTERNAL_SUPER_PREFIX", None)
        if "GIT_CONFIG_COUNT" in self.names:
            env.update(GIT_CONFIG_KEY_0="selftest.sentinel", GIT_CONFIG_VALUE_0="preserved")
        start = time.monotonic()
        status, output = run([self.shell, str(self.tree / "tools" / self.name)], cwd=self.root, env=env, timeout=300)
        self.unchanged()
        if "clippy" in self.name:
            summary = re.search(r"Ran (\d+) tests? in .+\n\nOK\b", output)
            tests = re.findall(r"^    def (test_\w+)\(", self.entrypoint.read_text(), re.M)
            expected = {f"BaselineTests_{shell}.{test}) ... ok" for shell in ("sh", "dash", "bash")
                        if shutil.which(shell, path=env["PATH"]) for test in tests}
            valid = (summary is not None and int(summary[1]) == len(expected) > 0
                     and all(test in output for test in expected))
            cases = len(expected)
        else:
            summary = re.search(r"(?:all cases behaved as expected|every case passed)", output)
            if "dco" in self.name:
                cases = 14
                actual = len(re.findall(r"^check-dco-selftest: ok: ", output, re.M))
            elif "docs-hygiene" in self.name:
                cases = len(re.findall(r'^ *assert "', self.entrypoint.read_text(), re.M))
                actual = len(re.findall(r"^check-docs-hygiene-selftest: .+ (?:ok|skipped.*)$", output, re.M))
            else:
                cases = len(re.findall(r"^expect_(?:result|refusal) ", self.entrypoint.read_text(), re.M))
                actual = len(re.findall(r"^ok ", output, re.M))
            valid = summary is not None and actual == cases > 0
        if status or not valid or "isolation boundary" in output:
            raise AssertionError(f"full decoy child: exit {status}\n{output}")
        self.full_output = output
        print(f"{self.name}: full decoy child exit 0 in {time.monotonic()-start:.2f}s; {cases} original checks; {summary[0]}; decoy unchanged", flush=True)


def main():
    check = Isolation(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "sh")
    try:
        check.matrix()
        check.failures()
        check.internal_prefix_refusal()
        check.full()
    finally:
        check.close()
    return 0


if __name__ == "__main__":
    try:
        sys.exit(test_temp.run_main(main))
    except (AssertionError, OSError, subprocess.SubprocessError) as error:
        print(f"selftest Git isolation: {error}", file=sys.stderr)
        sys.exit(1)
