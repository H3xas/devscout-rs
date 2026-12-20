"""Identity and retained evidence for an enforced benchmark round."""

import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile

import gitutil
from lanes import record, seal


def digest(path):
    with Path(path).open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def token(binding):
    return hashlib.sha256(json.dumps(binding, sort_keys=True).encode()).hexdigest()


def read(path):
    return seal.read_json(path)


def write(path, value):
    with tempfile.NamedTemporaryFile(mode='w', encoding='utf-8', dir=path.parent, delete=False) as file:
        temporary = Path(file.name)
        try:
            file.write(json.dumps(value, indent=1, sort_keys=True) + '\n')
            file.flush()
            os.fsync(file.fileno())
            os.replace(temporary, path)
            directory = os.open(path.parent, os.O_RDONLY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        finally:
            temporary.unlink(missing_ok=True)


@contextlib.contextmanager
def lock(root):
    root.mkdir(parents=True, mode=0o700, exist_ok=True)
    state = root.stat()
    if root.is_symlink() or state.st_uid != os.geteuid() or state.st_mode & 0o077:
        raise seal.SealError('round runtime must be an owner-only directory')
    lock_path = root / '.round.lock'
    fd = os.open(lock_path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, 'r+') as file:
        try:
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise seal.SealError('another process holds the round runtime lock') from None
        yield


def identity(batch, programs):
    return {'round': batch.round_id, 'seal': batch.seal['commit'],
            'policy': batch.prereg['tool_policy'], 'runtime': str(batch.round_root.resolve()),
            'history': str(batch.history.resolve()), 'cli': str(Path(batch.claude).resolve()),
            'cli_sha256': digest(batch.claude),
            'programs': {name: {'path': str(Path(path).resolve()), 'sha256': digest(path)}
                         for name, path in sorted(programs.items())}}


def _executable(path):
    if not path.is_absolute() or path.resolve(strict=True) != path or not path.is_file() or not os.access(path, os.X_OK):
        raise seal.SealError('release executable must be an absolute, regular executable inside its pinned layout')
    return {'path': str(path), 'sha256': digest(path)}


def _version(path):
    with tempfile.TemporaryDirectory() as isolated:
        result = subprocess.run([path, '--version'], check=True, capture_output=True, text=True, timeout=15,
                                env={'HOME': isolated, 'TMPDIR': isolated, 'PATH': '/usr/bin:/bin',
                                     'DISABLE_AUTOUPDATER': '1',
                                     'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC': '1'})
    return result.stdout.strip().split()


def release_identity(batch, *, versions=True):
    """Verify the committed release registration against the private build and toolchain."""
    p = batch.prereg
    tree = p['tree']
    root = batch.bench_root.resolve()
    receipt = root / 'releases' / tree['commit'] / 'build.json'
    folder = seal.round_path(batch.round_id)
    registration = f"{folder}/preregistration.json"
    predictions = f"{folder}/preregistration.md"
    try:
        owner = batch.bench_root.lstat()
        if not stat.S_ISDIR(owner.st_mode) or owner.st_uid != os.geteuid() or owner.st_mode & 0o077:
            raise seal.SealError('release benchmark root must be owner-only')
        registration_commit = gitutil.committed_clean(batch.repo, registration)['commit']
        gitutil.committed_clean(batch.repo, predictions)
        ref = gitutil._git(batch.repo, 'rev-parse', '--verify', tree['ref'] + '^{commit}').strip()
        inputs = {path: gitutil._git(batch.repo, 'rev-parse', '--verify', f'{ref}:{path}').strip()
                  for path in seal.BUILD_INPUTS}
        registered = seal.registration(batch.repo, batch.round_id)
        seal._matches_working_tree(batch.repo, registered)
        if registered['tree'] != tree or ref != tree['commit'] or inputs != tree['inputs']:
            raise seal.SealError('release commit or build inputs differ from the registration')
        saved = read(receipt)
        expected = {'schema': 'agent-outcome-build/1', 'commit': ref, 'inputs': inputs,
                    'version': seal.release_version(p), 'sha256': tree['binary_sha256']}
        if saved.keys() != expected.keys() | {'binary'} or any(saved[k] != v for k, v in expected.items()):
            raise seal.SealError('release build receipt differs from the registration')
        binary = Path(saved['binary'])
        if not binary.is_relative_to(receipt.parent) or (
                batch.devscout is not None and Path(batch.devscout) != binary):
            raise seal.SealError('release binary path differs from the build receipt')
        devscout = _executable(binary)
        cli_path = root / 'toolchain' / p['cli_version'] / 'claude.app' / 'Contents' / 'MacOS' / 'claude'
        if batch.claude not in ('claude', str(cli_path)):
            raise seal.SealError('CLI path differs from the private toolchain')
        cli = _executable(cli_path)
        if devscout['sha256'] != expected['sha256'] or cli['sha256'] != p['cli_sha256']:
            raise seal.SealError('release binary or CLI digest differs from the registration')
        if versions and (_version(binary) != ['devscout', expected['version']]
                         or _version(cli_path)[:1] != [p['cli_version']]):
            raise seal.SealError('release binary or CLI version differs from the registration')
    except (OSError, TypeError, gitutil.NotCommitted, subprocess.SubprocessError) as error:
        raise seal.SealError('release executable or build provenance is unavailable') from error
    return {'registration': registration_commit, 'registration_sha256': digest(batch.repo / registration),
            'auth': registered['auth'],
            'predictions_sha256': digest(batch.repo / predictions),
            'build_receipt_sha256': digest(receipt), 'tree': tree, 'devscout': devscout, 'cli': cli}


def bind(batch, *, create=False):
    path = batch.round_root / 'authority.json'
    binding = batch.binding
    if binding is None:
        raise seal.SealError('runtime identity has not been verified')
    if path.exists() or path.is_symlink():
        if read(path) != binding:
            raise seal.SealError('runtime authority differs from the round, seal or executable identity')
    elif create:
        if any(p.name != '.round.lock' for p in batch.round_root.iterdir()) or batch.records_dir.exists():
            raise seal.SealError('round already contains evidence without an authority receipt')
        write(path, binding)
    else:
        raise seal.SealError('round runtime authority receipt is missing')


def records(batch, plan):
    rows = record.load_round(batch.records_dir)
    expected = {item['lane']: item for item in plan}
    if rows.keys() - expected.keys():
        raise seal.SealError('round contains a lane outside the registered plan')
    if batch.records_dir.exists() and {p.name for p in batch.records_dir.iterdir()} != {f'{key}.json' for key in rows}:
        raise seal.SealError('round has an unexpected lane record path')
    binding = token(batch.binding)
    smoke_end = seal._epoch(read(batch.lanes_root / "smoke.json").get("ended_at"))
    if smoke_end is None or any(
            (seal._epoch(attempt["started_at"]) or 0) < smoke_end
            for row in rows.values() for attempt in row["attempts"]):
        raise seal.SealError("lane attempt predates verified smoke")
    if seal.lane_starts_after(batch.seal['epoch'], rows.values()):
        raise seal.SealError('lane or attempt predates the signed seal')
    for lane, row in rows.items():
        if row.get('authority') != binding or any(row[k] != expected[lane][k] for k in ('ticket', 'arm', 'run', 'base')):
            raise seal.SealError(f'{lane}: lane record authority differs')
        if row['state'] == 'unfinished':
            continue
        last = row['attempts'][-1]
        attempt = batch.lanes_root / lane / f"attempt-{last['n']}"
        source = read(attempt / 'attempt.json')
        if source.get('authority') != binding or any(source.get(k) != v for k, v in last.items()):
            raise seal.SealError(f'{lane}: final attempt receipt differs')
        if digest(attempt / 'stream.jsonl') != row['stream_sha256']:
            raise seal.SealError(f'{lane}: stream digest differs')
        if row['arm'] != 'void' and digest(attempt / 'diff.patch') != row['diff_sha256']:
            raise seal.SealError(f'{lane}: diff digest differs')
    return rows
