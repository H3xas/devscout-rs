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
        registered = batch.correction['prereg'] if batch.correction else seal.registration(batch.repo, batch.round_id)
        if not batch.correction:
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
    correction = batch.correction
    return {'registration': correction['registration'] if correction else registration_commit,
            'registration_sha256': correction['declaration']['registration_sha256'] if correction else digest(batch.repo / registration),
            'auth': registered['auth'],
            'predictions_sha256': correction['predictions_sha256'] if correction else digest(batch.repo / predictions),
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


CORRECTION_DIR = "classifier-amendment"


def correction_git_path(batch, row, attempt, path):
    """Prove the literal operand from the retained base and its diff without invoking the captured command."""
    if Path(path).is_absolute() or any(part in {'.', '..'} for part in Path(path).parts):
        return False
    base = row['base']
    if not isinstance(base, str) or len(base) != 40 or any(c not in '0123456789abcdef' for c in base):
        return False
    tracked = gitutil._git(batch.history, 'ls-tree', '-z', base, '--', f':(literal){path}')
    metadata, _, named = tracked.rstrip('\0').partition('\t')
    if not metadata.startswith(('100644 blob ', '100755 blob ')) or named != path:
        return False
    if any(line.startswith(('new file mode ', 'deleted file mode ', 'old mode ', 'new mode ',
                            'rename from ', 'rename to ', 'copy from ', 'copy to '))
           for line in (attempt / 'diff.patch').read_text(encoding='utf-8').splitlines()):
        return False
    probe = subprocess.run(['git', '-C', str(batch.history), 'rev-parse', '--verify', '--quiet',
                            '--end-of-options', path], capture_output=True)
    return probe.returncode == 1


def correction_witnesses(batch, rows):
    evidence = {}
    files = ('attempt.json', 'stream.jsonl', 'launch.json', 'settlement.json')
    for lane, row in rows.items():
        expected = set()
        for attempt in row['attempts']:
            name = f"attempt-{attempt['n']}"
            expected.add(name)
            folder = batch.lanes_root / lane / name
            paths = files + (('diff.patch', 'diff-u0.patch') if row['arm'] != 'void' else ())
            hashes = {}
            for file in paths:
                path = folder / file
                if path.resolve() != path or not path.is_file():
                    raise seal.SealError("classifier capture is missing or linked")
                hashes[file] = digest(path)
            evidence[f'{lane}/{name}'] = hashes
        if {path.name for path in (batch.lanes_root / lane).iterdir() if path.name.startswith('attempt-')} != expected:
            raise seal.SealError("classifier replay found an unexpected lane attempt")
    return evidence


def correction_public(amendment, authority, original, corrected):
    return {"schema": "agent-outcome-classifier-replay/1", "activation": amendment["activation"],
            "declaration": amendment["declaration"], "authority": authority,
            "original_records": original, "corrected_records": corrected,
            "changes": {lane: {"before": {"outside_paths": 1, "classifier_error": True},
                               "after": {"outside_paths": 0}} for lane in seal.CORRECTED_LANES}}


def check_correction_public(amendment, directory, rows, receipt):
    actual = {lane: digest(Path(directory) / f'{lane}.json') for lane in rows}
    previous = actual.copy()
    for lane in seal.CORRECTED_LANES:
        row = rows.get(lane)
        if not row or row.get('integrity') != {"outside_paths": 0}:
            raise seal.SealError("corrected lane still has a classifier flag or outside hit")
        original = dict(row, integrity={"outside_paths": 1, "classifier_error": True})
        previous[lane] = hashlib.sha256(record.dumps(original).encode()).hexdigest()
    authorities = {row.get("authority") for row in rows.values()}
    if (set(rows) != set(amendment['prereg']['lane_order']) or len(authorities) != 1
            or token(previous) != amendment['declaration']['original_records_sha256']
            or not all(seal.is_digest(value) for value in authorities)
            or receipt != correction_public(amendment, next(iter(authorities)), previous, actual)):
        raise seal.SealError("classifier replay receipt differs from the original and corrected records")
    return receipt


def correction_completion(intent_path, intent):
    return {"schema": "agent-outcome-classifier-completion/1", "intent_sha256": digest(intent_path),
            "activation": intent["public"]["activation"], "authority": intent["public"]["authority"]}


def checked_correction(batch, rows):
    if not batch.correction:
        return None
    directory = batch.round_root / CORRECTION_DIR
    intent_path, completion_path = directory / "intent.json", directory / "completed.json"
    try:
        private = directory.lstat()
        if (directory.resolve() != directory or not stat.S_ISDIR(private.st_mode)
                or private.st_uid != os.geteuid() or stat.S_IMODE(private.st_mode) != 0o700
                or any(path.is_symlink() for path in (intent_path, completion_path))):
            raise seal.SealError("classifier recovery evidence is not owner-only")
        intent = read(intent_path)
        if (read(completion_path) != correction_completion(intent_path, intent)
                or intent['public']['authority'] != token(batch.binding)
                or intent['smoke'] != digest(batch.lanes_root / 'smoke.json')
                or intent['captures'] != correction_witnesses(batch, rows)):
            raise seal.SealError("the completed classifier replay differs from the captures or authority")
        return check_correction_public(batch.correction, batch.records_dir, rows, intent['public'])
    except (OSError, KeyError, TypeError, ValueError) as error:
        raise seal.SealError("the completed classifier replay is missing or unreadable") from error
