"""A shared, serial model admission ledger for a release round."""

import hashlib
import json
import re
from dataclasses import asdict, dataclass
from decimal import Decimal, ROUND_CEILING
from pathlib import Path

import benchmark_host
from lanes import runtime, seal, usage


class Exhausted(seal.SealError):
    pass


def _price(value):
    if not isinstance(value, str) or not re.fullmatch(r'[0-9]{1,9}(?:\.[0-9]{1,12})?', value):
        raise seal.SealError('unreadable list price')
    return Decimal(value)


@dataclass(frozen=True)
class Limits:
    proof: str
    round: str
    total: str
    launch: str
    reserve: str
    proof_sessions: int

    def __post_init__(self):
        values = [_price(value) for value in (self.proof, self.round, self.total, self.launch, self.reserve)]
        if (not all(values) or values[0] + values[1] != values[2]
                or values[3] > min(values[:3]) or values[4] < values[3]
                or values[4] > values[2] or type(self.proof_sessions) is not int or self.proof_sessions < 1):
            raise seal.SealError('invalid spend limits')


@dataclass(frozen=True)
class Authority:
    lease: benchmark_host.HostAdmission
    limits: Limits

    def check_host(self):
        benchmark_host.check(self.lease)


def terminal(path):
    """Read the unique terminal result of a captured session."""
    if path.is_symlink() or not path.is_file():
        return None
    data = path.read_bytes()
    if not data.endswith(b'\n'):
        return None
    parser = usage.Parser()
    result_seen = False
    try:
        for line in data.splitlines():
            event = json.loads(line)
            if not isinstance(event, dict) or result_seen:
                return None
            result_seen = event.get('type') == 'result'
            parser.feed(line)
        if not result_seen:
            return None
        summary = parser.summary()
        price = summary['result'].get('total_cost_usd')
        charge = None
        if type(price) in (int, float):
            value = Decimal(str(price))
            if type(price) is float and value.is_finite() and value.as_tuple().exponent < -12:
                value = value.quantize(Decimal('0.000000000001'), rounding=ROUND_CEILING)
            try:
                charge = format(value, 'f')
                _price(charge)
            except seal.SealError:
                charge = None
        if charge is not None:
            if Decimal(charge) == 0 and not summary['infrastructure'] and (
                    summary['result'].get('is_error') or not summary['turns']):
                charge = None
        return {'price': charge, 'account_limit': summary['spend_limit'],
                'stream_sha256': hashlib.sha256(data).hexdigest()}
    except (ValueError, TypeError, seal.SealError):
        return None


class Ledger:
    def __init__(self, bench_root, round_id, identity, authority):
        self.bench_root = Path(bench_root).resolve()
        self.round_id = round_id
        self.root = self.bench_root / 'spend' / round_id
        self.path = self.root / 'ledger.json'
        self.seal_path = self.root / 'seal.json'
        self.authority = authority
        self.binding = {'schema': 'agent-outcome-spend/1', 'identity': identity,
                        'limits': asdict(authority.limits)}

    def open(self, *, create=False, round_seal=None, proof=None):
        self.check_host()
        with runtime.lock(self.root):
            if create and not self.path.exists() and not self.path.is_symlink():
                if any(path.name != '.round.lock' for path in self.root.iterdir()) or self._markers():
                    raise seal.SealError('spend evidence exists without its ledger')
                runtime.write(self.path, {'binding': self.binding, 'entries': {}})
            entries = self._read()
            self._recover(entries)
            for row in entries.values():
                if runtime.digest(self._marker(row).with_name('stream.jsonl')) != row['terminal']['stream_sha256']:
                    raise seal.SealError('settled launch stream differs from the spend ledger')
            if round_seal is not None:
                settled = {(row['slot'], Path(row['capture']).name, row['terminal']['stream_sha256'])
                           for row in entries.values() if row['phase'] == 'proof'}
                recorded = {(row['slot'], f"attempt-{row['attempt']}", row['stream_sha256'])
                            for row in proof['sessions']}
                if not settled or settled != recorded:
                    raise seal.SealError('committed proof differs from its settled model launches')
                transition = {'seal': round_seal, 'proof': proof['digest'],
                              'ledger': runtime.token(self.binding)}
                if self.seal_path.exists() or self.seal_path.is_symlink():
                    if runtime.read(self.seal_path) != transition:
                        raise seal.SealError('proof or seal differs from the spend authority')
                elif any(row['phase'] == 'round' for row in entries.values()):
                    raise seal.SealError('round entries exist without the proof-to-seal transition')
                else:
                    runtime.write(self.seal_path, transition)

    def check_host(self):
        self.authority.check_host()

    def _markers(self):
        round_root = seal.round_root(self.bench_root, self.round_id)
        return set(round_root.glob('lanes/*/attempt-*/launch.json')) | set(
            round_root.glob('lanes/smoke/run-*/*/launch.json')) | set(
            round_root.glob('judge/*/attempt-*/launch.json')) | set(
            (self.bench_root / 'judge-proof').glob(f'{self.round_id}-on-*/captures/*/attempt-*/launch.json'))

    def _marker(self, row):
        return self.bench_root / row['capture'] / 'launch.json'

    def _read(self):
        state = runtime.read(self.path)
        if state.keys() != {'binding', 'entries'} or state['binding'] != self.binding or not isinstance(state['entries'], dict):
            raise seal.SealError('spend ledger binding or schema differs')
        entries = state['entries']
        known = set()
        for launch, row in entries.items():
            if (not isinstance(row, dict) or row.keys() != {
                    'phase', 'slot', 'capture', 'terminal', 'host', 'phase_reservation', 'combined_reservation'}
                    or row['phase'] not in ('proof', 'round') or not isinstance(row['slot'], str)
                    or not row['slot'] or not isinstance(row['capture'], str)
                    or row['phase_reservation'] != self.authority.limits.launch
                    or row['combined_reservation'] != self.authority.limits.reserve
                    or not isinstance(row['host'], str) or not re.fullmatch(r'[0-9a-f]{32}', row['host'])):
                raise seal.SealError('malformed launch record')
            marker = self._marker(row)
            if (not marker.is_relative_to(self.bench_root) or marker.resolve() != marker
                    or launch != runtime.token([self.binding, row['capture']])):
                raise seal.SealError('invalid launch identity')
            if marker.exists():
                saved = runtime.read(marker)
                if saved != self._witness(launch, row):
                    raise seal.SealError('launch witness differs from the spend ledger')
                known.add(marker)
            elif row['terminal'] is not None:
                raise seal.SealError('settled launch has no witness')
            if row['terminal'] is not None:
                self._validate_terminal(row['terminal'])
                saved = runtime.read(marker.with_name('settlement.json'))
                if saved != row['terminal'] and not (
                        self._terminal_upgrade(launch, row, saved)
                        and terminal(marker.with_name('stream.jsonl')) == saved):
                    raise seal.SealError('settlement witness differs from the spend ledger')
        if known != self._markers():
            raise seal.SealError('launch witnesses differ from the spend ledger')
        return entries

    @staticmethod
    def _validate_terminal(result):
        if (not isinstance(result, dict) or result.keys() != {'price', 'account_limit', 'stream_sha256'}
                or type(result['account_limit']) is not bool or not seal.is_digest(result['stream_sha256'])):
            raise seal.SealError('malformed terminal settlement')
        if result['price'] is not None:
            _price(result['price'])

    def _witness(self, launch, row):
        return {'launch': launch, 'authority': runtime.token(self.binding),
                **{name: row[name] for name in ('phase', 'slot', 'phase_reservation', 'combined_reservation')}}

    def status(self):
        phases = {name: {'settled': Decimal(0), 'held': Decimal(0), 'counted': 0} for name in ('proof', 'round')}
        held = Decimal(0)
        for row in self._read().values():
            summary = phases[row['phase']]
            result = row['terminal']
            if result is None or not result['account_limit']:
                summary['counted'] += 1
            if result is None or result['price'] is None:
                held += _price(row['combined_reservation'])
                summary['held'] += _price(row['phase_reservation'])
            else:
                summary['settled'] += _price(result['price'])
        return {name: {key: str(value) for key, value in summary.items()} for name, summary in phases.items()} | {
            'combined_held': str(held)}

    def _write(self, entries):
        runtime.write(self.path, {'binding': self.binding, 'entries': entries})

    def _terminal_upgrade(self, launch, row, seen, *, authorize=False):
        previous = row['terminal']
        if seen.get('price') is None or previous != dict(seen, price=None):
            return False
        path = self._marker(row).with_name('settlement-upgrade.json')
        upgrade = {'launch': launch, 'previous': previous, 'settled': seen}
        if path.exists() or path.is_symlink():
            return runtime.read(path) == upgrade
        if authorize:
            # Persist the exact transition before either of the two records changes.
            runtime.write(path, upgrade)
        return authorize

    def _recover(self, entries):
        pending = [(key, row) for key, row in entries.items() if row['terminal'] is None or row['terminal']['price'] is None]
        if len(pending) > 1:
            raise seal.SealError('multiple unresolved model launches')
        for launch, row in pending:
            if row['host'] == self.authority.lease.generation:
                raise seal.SealError('a model launch is active or requires a new host admission to recover')
            witness = self._marker(row)
            seen = terminal(witness.with_name('stream.jsonl')) if witness.exists() else None
            if seen is None or seen['price'] is None:
                raise seal.SealError('previous model launch has unreconciled spend')
            recorded = witness.with_name('settlement.json')
            saved = runtime.read(recorded) if recorded.exists() or recorded.is_symlink() else None
            previous = row['terminal']
            if previous is not None:
                if not self._terminal_upgrade(launch, row, seen, authorize=saved == previous):
                    raise seal.SealError('previous model launch has unreconciled spend')
            elif saved not in (None, seen):
                raise seal.SealError('recovered stream differs from the settlement witness')
            runtime.write(recorded, seen)
            row['terminal'] = seen
            self._write(entries)

    def _room(self, entries, phase, slot, cap):
        limits = self.authority.limits
        counted = [row for row in entries.values() if row['phase'] == phase
                   and not row['terminal']['account_limit']]
        if phase == 'proof' and len(counted) >= limits.proof_sessions:
            raise Exhausted('proof session ceiling reached')
        if sum(row['slot'] == slot for row in counted) >= cap:
            raise Exhausted('attempt ceiling reached')
        total = sum(_price(row['terminal']['price']) for row in entries.values())
        phase_total = sum(_price(row['terminal']['price']) for row in entries.values() if row['phase'] == phase)
        if (phase_total + _price(limits.launch) > _price(getattr(limits, phase))
                or total + _price(limits.reserve) > _price(limits.total)):
            raise Exhausted('estimated list price leaves no room for another launch')

    def room(self, phase, slot, cap):
        self.check_host()
        with runtime.lock(self.root):
            entries = self._read()
            self._require_settled(entries)
            self._room(entries, phase, slot, cap)

    @staticmethod
    def _require_settled(entries):
        if any(row['terminal'] is None or row['terminal']['price'] is None for row in entries.values()):
            raise seal.SealError('another model launch is active or has unreconciled spend')

    def reserve(self, phase, slot, cap, directory):
        self.check_host()
        directory = Path(directory)
        capture = str(directory.resolve(strict=True).relative_to(self.bench_root))
        with runtime.lock(self.root):
            entries = self._read()
            self._require_settled(entries)
            self._room(entries, phase, slot, cap)
            launch = runtime.token([self.binding, capture])
            if launch in entries or (directory / 'launch.json').exists():
                raise seal.SealError('duplicate launch reservation')
            row = {'phase': phase, 'slot': slot, 'capture': capture, 'terminal': None,
                   'host': self.authority.lease.generation, 'phase_reservation': self.authority.limits.launch,
                   'combined_reservation': self.authority.limits.reserve}
            entries[launch] = row
            self._write(entries)
            runtime.write(directory / 'launch.json', self._witness(launch, row))
            return launch

    def settle(self, launch):
        self.check_host()
        with runtime.lock(self.root):
            entries = self._read()
            if launch not in entries:
                raise seal.SealError('settlement has no launch reservation')
            row = entries[launch]
            settled = terminal(self._marker(row).with_name('stream.jsonl'))
            if row['terminal'] is not None and row['terminal'] != settled:
                raise seal.SealError('terminal stream differs from the prior settlement')
            if settled is not None:
                witness = self._marker(row).with_name('settlement.json')
                if witness.exists() and runtime.read(witness) != settled:
                    raise seal.SealError('terminal stream differs from the settlement witness')
                runtime.write(witness, settled)
                row['terminal'] = settled
                self._write(entries)
            return settled
