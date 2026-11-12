import {test} from 'node:test';
import assert from 'node:assert/strict';
import {byteOffset, normalizedBoundaryOracle, grammarObservation, boundaryDifferences} from './boundaries.mjs';
import {oracle} from './oracle.mjs';
import {fileURLToPath} from 'node:url';

const root = fileURLToPath(new URL('.', import.meta.url));
test('compiler boundary offsets and property targets retain Unicode coordinates', () => {
  const template = "π😀 {{ '}}' + name }}";
  const result = normalizedBoundaryOracle(oracle({id: 'unicode', template, origin: {}}, root), template);
  assert.equal(result.outcome, 'accepted');
  const bytes = Buffer.from(template);
  assert.deepEqual(result.interpolations.map(s => bytes.subarray(s.start, s.end).toString()), ["'}}' + name"]);
  assert.deepEqual(result.occurrences.map(o => bytes.subarray(o.start, o.end).toString()), ['name']);
  assert.equal(byteOffset(template, 4), 7);
  assert.throws(() => byteOffset(template, 2), /surrogate/);
  for (const bad of [-1, 0.5, NaN, template.length + 1]) assert.throws(() => byteOffset(template, bad));
});

test('text and plain attributes keep their independent baseline refusal results', () => {
  const result = template => normalizedBoundaryOracle(oracle({id: 'context', template, origin: {}}, root), template);
  const text = result('{{a<b}}');
  assert.equal(text.outcome, 'refused');
  assert.equal(text.interpolations.length, 0);
  assert.ok(text.diagnostics.length);
  const attr = result('<p title="{{a<b}}"></p>');
  assert.equal(attr.outcome, 'accepted');
  assert.deepEqual(attr.interpolations, [{start: 12, end: 15}]);
  assert.deepEqual(attr.occurrences.map(o => o.name), ['a', 'b']);
});

test('comparison retains missing spans and refusals rather than counting an empty result as success', () => {
  const accepted = {outcome: 'accepted', interpolations: [{start: 2, end: 3}]};
  assert.deepEqual(boundaryDifferences(accepted, accepted.interpolations, false), []);
  assert.deepEqual(boundaryDifferences(accepted, [{end: 3, start: 2}], false), []);
  assert.deepEqual(boundaryDifferences(accepted, [], false), ['interpolation-spans']);
  assert.deepEqual(boundaryDifferences(accepted, [], true), ['unexpected-refusal', 'interpolation-spans']);
  const refused = {outcome: 'refused', interpolations: []};
  assert.deepEqual(boundaryDifferences(refused, [], false), ['baseline-refusal-not-preserved']);
  assert.deepEqual(boundaryDifferences(refused, accepted.interpolations, true), ['baseline-refusal-not-preserved']);
  assert.deepEqual(boundaryDifferences(refused, [], true), []);
});

test('grammar observation requires complete nodes and accounts for zero-width missing nodes', () => {
  const text = '{{ x }}';
  const node = {kind: 'interpolation', start: 0, end: 7, error: false, missing: false, hasError: false, children: []};
  assert.deepEqual(grammarObservation(node, text), {interpolations: [{start: 3, end: 4}], errors: []});
  const broken = {...node, hasError: true, children: [{...node, kind: '}}', start: 7, end: 7, missing: true}]};
  assert.equal(grammarObservation(broken, text).errors.length, 1);
  assert.throws(() => grammarObservation({...node, end: 6}, text), /incomplete/);
  assert.throws(() => grammarObservation({...broken, hasError: false}, text), /accounting/);
  assert.throws(() => grammarObservation({...node, children: [{}]}, text), /malformed/);
});

test('grammar roots may omit whitespace but cannot omit non-whitespace source bytes', () => {
  const text = '  {{ x }}\n';
  const root = {kind: 'document', start: 2, end: 9, error: false, missing: false, hasError: false, children: [
    {kind: 'interpolation', start: 2, end: 9, error: false, missing: false, hasError: false, children: []},
  ]};
  assert.deepEqual(grammarObservation(root, text).interpolations, [{start: 5, end: 6}]);
  assert.throws(() => grammarObservation(root, 'x {{ x }}\n'), /incomplete/);
});

test('empty interpolation payloads retain a zero-width span', () => {
  const text = '{{   }}';
  const root = {kind: 'interpolation', start: 0, end: 7, error: false, missing: false, hasError: false, children: []};
  assert.deepEqual(grammarObservation(root, text).interpolations, [{start: 5, end: 5}]);
});
