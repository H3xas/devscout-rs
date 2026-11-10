import {readFileSync, writeFileSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {base, hash, json, loadCorpus, requireThat, compiler, options} from './schema.mjs';
import {oracle} from './oracle.mjs';

const root = fileURLToPath(new URL('.', import.meta.url)).replace(/\/$/, '');
const repo = fileURLToPath(new URL('../..', import.meta.url));
const {cases, digest} = loadCorpus(root);
const git = (...args) => execFileSync('git', args, {cwd: repo, encoding: 'utf8'}).trim();
requireThat(git('rev-parse', 'HEAD') === base, 'baseline must run at original base');
requireThat(git('diff', base, '--', 'src', 'Cargo.lock', 'Cargo.toml') === '', 'production baseline source changed');
const oracleRows = cases.map(c => oracle(c, root));
writeFileSync(root + '/baseline/oracle.json', json(oracleRows));
execFileSync('cargo', ['test', '--locked', '--offline', '--test', 'angular_scope_baseline', 'angular_scope_original_projection', '--', '--ignored', '--exact'], {
  cwd: repo, stdio: 'inherit', env: {...process.env, ANGULAR_SCOPE_INPUT: root + '/corpus/cases.json', ANGULAR_SCOPE_OUTPUT: root + '/baseline/product.json'},
});
const product = JSON.parse(readFileSync(root + '/baseline/product.json'));
const totals = {templates: 0, propertyOccurrences: 0, targetAgreements: 0, wrongTargets: 0, missingOccurrences: 0, extraOccurrences: 0, parserFailures: 0, devscoutRefusals: 0, unrepresented: 0};
const breakdown = {};
const differences = [];
for (let i = 0; i < cases.length; i++) {
  const c = cases[i], o = oracleRows[i], p = product[i];
  requireThat(c.id === p.id && c.id === o.id, 'baseline ordering');
  const counts = {...totals};
  for (const key in counts) counts[key] = 0;
  counts.templates = 1;
  counts.propertyOccurrences = counts.unrepresented = o.occurrences.length;
  counts.parserFailures = o.diagnostics.length;
  counts.devscoutRefusals = p.scan.gaps?.length ?? 0;
  const expected = new Map();
  const actual = new Map();
  for (const occurrence of o.occurrences.filter(r => r.classification === 'component')) {
    const key = occurrence.name + ':' + occurrence.line;
    expected.set(key, (expected.get(key) ?? 0) + 1);
  }
  for (const r of p.scan.reads ?? []) {
    const key = r.name + ':' + r.line;
    actual.set(key, (actual.get(key) ?? 0) + 1);
  }
  const projection = [];
  for (const key of new Set([...expected.keys(), ...actual.keys()])) {
    const e = expected.get(key) ?? 0, a = actual.get(key) ?? 0;
    if (e !== a) projection.push({key, expected: e, actual: a});
  }
  differences.push({id: c.id, identity: 'unrepresented', occurrenceCount: o.occurrences.length, projection, parserDiagnostics: o.diagnostics, refusals: p.scan.gaps ?? []});
  for (const key in totals) totals[key] += counts[key];
  for (const group of ['source:' + c.source, ...c.forms.map(f => 'form:' + f)]) {
    const target = breakdown[group] ??= Object.fromEntries(Object.keys(totals).map(k => [k, 0]));
    for (const key in target) target[key] += counts[key];
  }
}
const version = cmd => execFileSync(cmd, ['--version'], {encoding: 'utf8'}).trim();
const files = ['oracle.json', 'product.json'];
writeFileSync(root + '/baseline/report.json', json({schemaVersion: 1, base, tree: git('rev-parse', 'HEAD^{tree}'), productionSourceIdentity: git('rev-parse', 'HEAD:src'), compiler, options, manifestDigest: digest, versions: {node: process.version, npm: version('npm'), cargo: version('cargo'), rustc: version('rustc')}, totals, breakdown, identityMetrics: 'unrepresented: no original declaration/occurrence trace; agreement/wrong/missing/extra counts are unmeasurable, not zero-error claims', artifacts: files.map(path => ({path, sha256: hash(readFileSync(root + '/baseline/' + path))})), differences}));
console.log(json({manifestDigest: digest, totals, breakdown}));
