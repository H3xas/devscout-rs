import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync, cpSync, writeFileSync, readFileSync, rmSync, mkdirSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {loadCorpus, read, json, hash, unique} from './schema.mjs';
import {compare} from './compare.mjs';
import {validateTrace, validatePositiveRules} from './validate.mjs';
import {validateDeliberate} from './mutations.mjs';
import {loadCurrentCorpus, validateStructural, structuralCases} from './structural.mjs';

const root = fileURLToPath(new URL('.', import.meta.url));
test('projection launches the binary from default, absolute and repo-relative Cargo target directories', {skip: process.platform === 'win32'}, () => {
  const scratch = mkdtempSync(join(tmpdir(), 'angular-build-path-'));
  try {
    for (const target of [undefined, '', join(scratch, 'absolute target'), 'relative target']) {
      const repo = join(scratch, 'repo');
      mkdirSync(repo, {recursive: true});
      const directory = target?.startsWith('/') ? target : join(repo, target || 'target');
      const log = join(scratch, 'invocations.jsonl');
      rmSync(log, {force: true});
      mkdirSync(join(directory, 'debug'), {recursive: true});
      writeFileSync(join(directory, 'debug/devscout'), `#!${process.execPath}
import {appendFileSync, mkdirSync, writeFileSync} from 'node:fs';
appendFileSync(${JSON.stringify(log)}, JSON.stringify(process.argv.slice(2)) + '\\n');
mkdirSync('.scout/graph', {recursive: true});
writeFileSync('.scout/graph/graph.json', JSON.stringify({edges: [], template_unsupported: []}));
writeFileSync('.scout/graph/fragments-v1.json', JSON.stringify({build_identity: 'fixture'}));
`, {mode: 0o755});
      const env = {...process.env};
      delete env.CARGO_TARGET_DIR;
      if (target !== undefined) env.CARGO_TARGET_DIR = target;
      const program = `import {rmSync} from 'node:fs';
import {checkProjection} from ${JSON.stringify(new URL('./projection.mjs', import.meta.url).href)};
const result = checkProjection(${JSON.stringify(repo)}, [], []);
rmSync(result.scratch, {recursive: true});
if (result.buildIdentity !== 'fixture') throw new Error('wrong projection binary');`;
      execFileSync(process.execPath, ['--input-type=module', '-e', program], {cwd: scratch, env});
      assert.deepEqual(readFileSync(log, 'utf8').trim().split('\n').map(line => JSON.parse(line)), [
        ['init', '--no-hooks', '--no-map'], ['map', '.'], ['map', '.'],
      ]);
      if (target === undefined) {
        assert.throws(() => execFileSync(process.execPath, ['--input-type=module', '-e', program], {
          cwd: scratch, env: {...env, CARGO_TARGET_DIR: join(scratch, 'missing target')}, stdio: 'pipe',
        }), /ENOENT/);
        assert.equal(readFileSync(log, 'utf8').trim().split('\n').length, 3);
      }
      rmSync(repo, {recursive: true});
    }
  } finally { rmSync(scratch, {recursive: true}); }
});

function corpusFixture(edit) {
  const path = mkdtempSync(join(tmpdir(), 'angular-contract-'));
  cpSync(root + '/corpus', path + '/corpus', {recursive: true});
  cpSync(root + '/package-lock.json', path + '/package-lock.json');
  try { edit(path); } finally { rmSync(path, {recursive: true}); }
}
test('manifest refuses changed compiler, options, source, missing source, case count and duplicate case IDs', () => {
  for (const edit of [
    m => m.compiler = '19.0.0', m => m.options = {}, m => m.caseCount++,
    m => m.sources[0].sha256 = '0'.repeat(64), m => m.compilerIntegrity = 'wrong',
    m => m.sources[0].path = '../escape',
  ]) corpusFixture(path => {
    const manifest = read(path + '/corpus/manifest.json'); edit(manifest);
    writeFileSync(path + '/corpus/manifest.json', json(manifest));
    assert.throws(() => loadCorpus(path));
  });
  corpusFixture(path => {
    const manifest = read(path + '/corpus/manifest.json');
    rmSync(path + '/corpus/' + manifest.sources[0].path);
    assert.throws(() => loadCorpus(path));
  });
  corpusFixture(path => {
    const manifest = read(path + '/corpus/manifest.json');
    const cases = read(path + '/corpus/cases.json'); cases[1].id = cases[0].id;
    const bytes = json(cases); manifest.casesSha256 = hash(bytes);
    writeFileSync(path + '/corpus/cases.json', bytes);
    writeFileSync(path + '/corpus/manifest.json', json(manifest));
    assert.throws(() => loadCorpus(path), /duplicate/);
  });
});

const c = {id: 'local', template: '{{x}}     @let x = 1;', forms: ['let']};
const expected = {id: c.id, diagnostics: [], occurrences: [{occurrenceId: 'binding:2:3:PropertyRead', kind: 'PropertyRead', receiver: 'ImplicitReceiver', name: 'x', start: 2, end: 3, target: {kind: 'LetDeclaration', name: 'x', start: 10, end: 20}, classification: 'entity'}]};
const analysis = {scan: {}, refusals: [], occurrences: [{name: 'x', start: 2, end: 3, line: 1, kind: 'PropertyRead', receiver: 'ImplicitReceiver', event: false, keyed: false, target: {kind: 'LetDeclaration', name: 'x', span: {start: 10, end: 20}}, classification: 'entity'}]};
test('comparison catches declaration swaps, missing and extra occurrences, duplicate oracle IDs and unlisted refusals', () => {
  assert.equal(compare(c, expected, analysis, []).differences.length, 0);
  const swapped = structuredClone(analysis); swapped.occurrences[0].target.span.start++;
  assert.equal(compare(c, expected, swapped, []).differences.length, 1);
  const missing = structuredClone(analysis); missing.occurrences = [];
  assert.equal(compare(c, expected, missing, []).differences[0].kind, 'missing');
  const extra = structuredClone(analysis); extra.occurrences.push({...extra.occurrences[0], start: 4});
  assert.equal(compare(c, expected, extra, []).differences[0].kind, 'extra');
  const duplicate = structuredClone(expected); duplicate.occurrences.push(duplicate.occurrences[0]);
  assert.throws(() => compare(c, duplicate, analysis, []), /duplicate/);
  const refusal = {scan: {gaps: [{line: 1, reason: 'unparsed-expression'}]}, occurrences: [], refusals: [{reason: 'unmodeled', span: {start: 0, end: 5}, line: 1}]};
  assert.throws(() => compare(c, expected, refusal, []), /unlisted refusal/);
});
test('trace completion and current binary identity are mandatory', () => {
  const identity = 'a'.repeat(64);
  validateTrace([{id: c.id, buildIdentity: identity}], [c], identity);
  assert.throws(() => validateTrace([], [c], identity), /completion/);
  assert.throws(() => validateTrace([{id: c.id, buildIdentity: 'b'.repeat(64)}], [c], identity), /stale/);
  assert.throws(() => validateTrace([{id: c.id}], [c], identity), /stale/);
  assert.throws(() => unique([{id: 'x'}, {id: 'x'}], 'id'), /duplicate/);
});
test('a refusal ledger cannot excuse blanket refusal of positive scope rules', () => {
  const rules = read(root + '/rules.json');
  const ids = [...new Set(rules.rules.flatMap(r => r.positiveCases))];
  const results = ids.map(id => ({id, agreements: 0}));
  const oracleRows = ids.map(id => ({id, diagnostics: []}));
  const trace = ids.map(id => ({id, analysis: {refusals: [{reason: 'blanket'}], occurrences: []}}));
  assert.throws(() => validatePositiveRules(rules, results, oracleRows, trace), /positive binding/);
});
test('malformed, incomplete and unviable mutation records cannot pass', () => {
  const rules = read(root + '/rules.json');
  assert.throws(() => validateDeliberate({}, rules), /malformed/);
  assert.throws(() => validateDeliberate({schemaVersion: 1, baselineStatus: 0, sources: [], outcomes: []}, rules), /missing/);
  const outcomes = rules.rules.map(rule => ({rule: rule.id, outcome: 'caught', buildStatus: 1, testStatus: 101, test: 'ngtemplate::scope_tests::' + rule.test, beforeSha256: 'a', mutantSha256: 'b'}));
  assert.throws(() => validateDeliberate({schemaVersion: 1, baselineStatus: 0, sources: [], outcomes}, rules), /unviable/);
});

test('structural cohort cannot lose a case, drift from the frozen corpus or change bytes', () => {
  for (const edit of [
    path => rmSync(path + '/corpus/structural.json'),
    path => {
      const manifest = read(path + '/corpus/structural-manifest.json');
      manifest.baseManifestDigest = '0'.repeat(64);
      writeFileSync(path + '/corpus/structural-manifest.json', json(manifest));
    },
    path => writeFileSync(path + '/corpus/structural.json', '[]'),
    path => {
      const cases = read(path + '/corpus/structural.json');
      cases.pop();
      const bytes = json(cases);
      writeFileSync(path + '/corpus/structural.json', bytes);
      const manifest = read(path + '/corpus/structural-manifest.json');
      manifest.caseCount = cases.length;
      manifest.casesSha256 = hash(bytes);
      writeFileSync(path + '/corpus/structural-manifest.json', json(manifest));
    },
  ]) corpusFixture(path => {
    edit(path);
    assert.throws(() => loadCurrentCorpus(path));
  });
  assert.equal(loadCurrentCorpus(root).cases.length, loadCorpus(root).cases.length + structuralCases.length);
});

test('structural positive forms cannot pass by missing, refusing or misbinding a site', () => {
  const ids = structuralCases.map(id => 'structural-' + id);
  const results = ids.map(id => ({id, differences: []}));
  const oracle = ids.map(id => ({id, diagnostics: []}));
  const trace = ids.map(id => ({id, analysis: {refusals: []}}));
  validateStructural(results, oracle, trace);
  assert.throws(() => validateStructural(results.slice(1), oracle, trace), /positive rule/);
  for (const broken of [
    () => results[0].differences.push({kind: 'target-or-occurrence'}),
    () => oracle[0].diagnostics.push({message: 'invalid'}),
    () => trace[0].analysis.refusals.push({reason: 'blanket'}),
  ]) {
    broken();
    assert.throws(() => validateStructural(results, oracle, trace), /positive rule/);
    results[0].differences = [];
    oracle[0].diagnostics = [];
    trace[0].analysis.refusals = [];
  }
});
