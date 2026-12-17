"""Identity and retained evidence for an enforced benchmark round."""

import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import tempfile

from lanes import record, seal


def digest(path):
    with Path(path).open('rb') as file:
        return hashlib.file_digest(file, 'sha256').hexdigest()


def token(binding):
    return hashlib.sha256(json.dumps(binding, sort_keys=True).encode()).hexdigest()


def read(path):
    if path.is_symlink():
        raise seal.SealError(f'{path.name}: linked receipt')
    try:
        value = json.loads(path.read_text(encoding='utf-8'))
    except (OSError, ValueError) as error:
        raise seal.SealError(f'{path.name}: unreadable receipt: {error}') from error
    if not isinstance(value, dict):
        raise seal.SealError(f'{path.name}: receipt must be an object')
    return value


def write(path, value):
    with tempfile.NamedTemporaryFile(mode='w', encoding='utf-8', dir=path.parent, delete=False) as file:
        temporary = Path(file.name)
        try:
            file.write(json.dumps(value, indent=1, sort_keys=True) + '\n')
            file.flush()
            os.fsync(file.fileno())
            os.replace(temporary, path)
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
