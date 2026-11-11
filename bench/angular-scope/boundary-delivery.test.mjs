import {test} from 'node:test';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';
import {oracle} from './oracle.mjs';
import {normalizedBoundaryOracle} from './boundaries.mjs';
import {read} from './schema.mjs';
import {loadCurrentCorpus} from './structural.mjs';
import {validateSelection, inlineOrigin, mappedAnalysis} from './boundary-delivery.mjs';

const root = fileURLToPath(new URL('.', import.meta.url));
const corpus = loadCurrentCorpus(root);
const selection = read(root + '/boundary-selection.json');

test('selection counts are reconstructed from the complete pinned observations', () => {
  const result = validateSelection(selection, corpus);
  assert.equal(result.selected, 'current-scanner');
  assert.equal(result.strictImprovement, false);
  assert.equal(result.safeAdapter, false);
});

test('missing, corrupt and incomplete evaluation inputs cannot select a parser', () => {
  for (const mutate of [
    r => {r.rows = [];}, r => {r.rows.pop();}, r => {r.rows.reverse();},
    r => {delete r.rows[0].scanner;}, r => {delete r.rows[0].oracle;},
    r => {r.groups.conformance.scannerDisagreements = 0;},
    r => {r.rows[0].scanner.interpolations = [{start: -1, end: 9}];},
    r => {r.rows[0].templateSha256 = 'bad';},
    r => {r.manifestDigest = 'bad';}, r => {r.compiler = '20.0.0';},
    r => {r.candidate.requiredVersion = '0.9.2';},
    r => {r.candidateBindingIdentity = 'represented';},
    r => {r.rows.find(row => row.candidateDifferences.length).candidateDifferences = [];},
    r => {delete r.recovery;}, r => {r.recovery[0].candidateLaterWithConservativeRefusal = true;},
  ]) {
    const bad = structuredClone(selection); mutate(bad);
    assert.throws(() => validateSelection(bad, corpus));
  }
  for (const bad of [null, {}, [], {rows: []}]) assert.throws(() => validateSelection(bad, corpus));
});

test('source mapping preserves Unicode, escaped delimiter bytes and declaration targets', () => {
  const text = "π😀\n{{ '}}' + title }}";
  const origin = inlineOrigin(text);
  assert.ok(origin.source.includes('\\n'));
  const at = Buffer.from(text).indexOf('title');
  const value = mappedAnalysis({scan: {reads: [{name: 'title', line: 2}], gaps: []}, occurrences: [{start: at, end: at + 5, line: 2, target: {span: {start: at, end: at + 5}}}], refusals: []}, origin);
  const o = value.occurrences[0];
  assert.equal(Buffer.from(origin.source).subarray(o.start, o.end).toString(), 'title');
  assert.deepEqual(o.target.span, {start: o.start, end: o.end});
  assert.equal(value.scan.reads[0].line, 1);
  assert.throws(() => origin.offset(-1));
});

test('decoded attribute compiler spans map to raw entities before UTF-8 conversion', () => {
  const template = 'π😀 <p title="{{ &quot;}}&quot; + title }}"></p>';
  const result = normalizedBoundaryOracle(oracle({id: 'entity', template, origin: {}}, root, {originalCoordinates: true}), template);
  assert.equal(result.outcome, 'accepted');
  const bytes = Buffer.from(template), occurrence = result.occurrences[0];
  assert.equal(bytes.subarray(occurrence.start, occurrence.end).toString(), 'title');
  const span = result.interpolations[0];
  assert.equal(bytes.subarray(span.start, span.end).toString(), '&quot;}}&quot; + title');
});
