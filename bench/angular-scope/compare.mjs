import {hash, requireThat, unique} from './schema.mjs';

const bytes = (text, offset) => Buffer.byteLength(text.slice(0, offset));
export function normalizeOracle(record, template) {
  return {...record, occurrences: record.occurrences.map(o => ({
    ...o, start: bytes(template, o.start), end: bytes(template, o.end),
    target: o.target ? {...o.target, kind: o.target.kind.replace(/\$\d+$/, ''), start: bytes(template, o.target.start), end: bytes(template, o.target.end)} : null,
    classification: o.name === '$any' && o.receiver === 'ImplicitReceiver' ? 'intrinsic' : o.classification,
  }))};
}
export function compare(caseRecord, oracleRecord, analysis, ledger) {
  const oracle = normalizeOracle(oracleRecord, caseRecord.template);
  const recovery = ['boundary-unterminated-quote', 'boundary-unterminated-quote-newline'].includes(caseRecord.id);
  if (recovery) {
    requireThat(!oracle.diagnostics.length && !oracle.occurrences.length, 'recovery exception baseline');
    const start = Buffer.from(caseRecord.template).indexOf('later');
    requireThat(start >= 0, 'recovery exception input');
    oracle.occurrences.push({occurrenceId: `binding:${start}:${start + 5}:PropertyRead`, kind: 'PropertyRead', receiver: 'ImplicitReceiver', name: 'later', start, end: start + 5, target: null, classification: 'component'});
  }
  unique(oracle.occurrences, 'occurrenceId');
  const differences = [];
  const used = new Set();
  const refusals = analysis.refusals;
  for (const refusal of refusals) {
    const entry = ledger.find(e => e.id === caseRecord.id && e.reason === refusal.reason && e.start === refusal.span.start && e.end === refusal.span.end);
    requireThat(entry, `unlisted refusal ${caseRecord.id}: ${JSON.stringify(refusal)}`);
    requireThat(entry.templateSha256 === hash(caseRecord.template) && entry.productionDiagnostic === 'unparsed-expression', 'refusal provenance');
    requireThat(analysis.scan.gaps.some(g => g.line === refusal.line && g.reason === 'unparsed-expression'), 'refusal without production diagnostic');
    requireThat(!analysis.occurrences.some(o => o.start >= refusal.span.start && o.start < refusal.span.end), 'refused region emitted an occurrence');
  }
  const refused = o => refusals.some(r => o.start >= r.span.start && o.start < r.span.end);
  if (oracle.diagnostics.length) {
    if (!refusals.length || analysis.occurrences.length) {
      differences.push({kind: 'parser-invalid-without-template-refusal', diagnostics: oracle.diagnostics});
    }
  }
  for (const expected of oracle.occurrences) {
    if (refused(expected) || expected.classification === 'intrinsic') continue;
    const index = analysis.occurrences.findIndex((o, i) => !used.has(i) && !o.keyed && o.start === expected.start && o.name === expected.name && o.event === expected.occurrenceId.startsWith('event:'));
    if (index < 0) { differences.push({kind: 'missing', expected}); continue; }
    used.add(index);
    const actual = analysis.occurrences[index];
    const expectedReceiver = expected.classification === 'nested' ? 'Nested' : expected.receiver;
    const target = expected.target ? {kind: expected.target.kind, name: expected.target.name, span: {start: expected.target.start, end: expected.target.end}} : null;
    const sameTarget = target === null ? actual.target === null : actual.target?.kind === target.kind && actual.target.name === target.name && actual.target.span.start === target.span.start && actual.target.span.end === target.span.end;
    if (actual.kind !== expected.kind || actual.end !== expected.end || actual.receiver !== expectedReceiver || actual.classification !== expected.classification || !sameTarget) {
      differences.push({kind: 'target-or-occurrence', expected, actual});
    }
  }
  analysis.occurrences.forEach((o, i) => {if (!o.keyed && !used.has(i)) differences.push({kind: 'extra', actual: o});});
  return {id: caseRecord.id, differences, refusals, agreements: used.size - differences.filter(d => d.kind === 'target-or-occurrence').length};
}
