import {execFileSync} from 'node:child_process';
import {readFileSync, writeFileSync, mkdtempSync, mkdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {json, read, requireThat, hash} from './schema.mjs';
import {oracle} from './oracle.mjs';
import {loadCurrentCorpus, validateStructural} from './structural.mjs';
import {compare} from './compare.mjs';
import {checkProjection} from './projection.mjs';
import {originalLiteral} from './source-origins.mjs';
import {validateTrace, validatePositiveRules} from './validate.mjs';

export function checkCurrent(root, {origins = false} = {}) {
  const {cases, digest, frozenDigest, revision} = loadCurrentCorpus(root);
  const repo = fileURLToPath(new URL('../..', import.meta.url));
  const temporary = mkdtempSync(join(tmpdir(), 'angular-scope-'));
  const path = join(temporary, 'trace.json');
  const input = join(temporary, 'cases.json');
  writeFileSync(input, json(origins ? cases.map(c => ({...c, sourceOrigin: originalLiteral(c, root)})) : cases));
  const oracleRows = cases.map(c => oracle(c, root, {originalCoordinates: true}));
  execFileSync('cargo', ['test', '--offline', '--locked', '--lib', 'ngtemplate::oracle_tests::angular_scope_current_trace', '--', '--ignored', '--exact'], {
    cwd: repo, stdio: 'inherit', env: {...process.env, ANGULAR_SCOPE_INPUT: input, ANGULAR_SCOPE_OUTPUT: path},
  });
  const trace = read(path);
  requireThat(JSON.stringify(trace.map(r => r.id)) === JSON.stringify(cases.map(c => c.id)), 'trace completion/case set');
  const ledger = read(root + '/refusals.json');
  mkdirSync(repo + '/out/angular-scope', {recursive: true});
  writeFileSync(repo + '/out/angular-scope/trace.json', json(trace));
  writeFileSync(repo + '/out/angular-scope/oracle.json', json(oracleRows));
  const results = cases.map((c, i) => compare(c, oracleRows[i], trace[i].analysis, ledger));
  validatePositiveRules(read(root + '/rules.json'), results, oracleRows, trace);
  for (const entry of ledger) requireThat(trace.some(row => row.id === entry.id && row.analysis.refusals.some(r => r.reason === entry.reason && r.span.start === entry.start && r.span.end === entry.end)), 'stale refusal entry');
  const report = {schemaVersion: 1, manifestDigest: digest, frozenManifestDigest: frozenDigest, corpusRevision: revision, results, disagreements: results.reduce((n, r) => n + r.differences.length, 0)};
  mkdirSync(repo + '/out/angular-scope', {recursive: true});
  writeFileSync(repo + '/out/angular-scope/trace.json', json(trace));
  writeFileSync(repo + '/out/angular-scope/oracle.json', json(oracleRows));
  writeFileSync(repo + '/out/angular-scope/report.json', json(report));
  requireThat(report.disagreements === 0, `${report.disagreements} disagreements; see out/angular-scope/report.json`);
  validateStructural(results, oracleRows, trace);
  execFileSync('cargo', ['build', '--offline', '--locked', '--bin', 'devscout'], {cwd: repo, stdio: 'inherit'});
  const projection = checkProjection(repo, cases, trace);
  validateTrace(trace, cases, projection.buildIdentity);
  report.provenance = {
    head: execFileSync('git', ['rev-parse', 'HEAD'], {cwd: repo, encoding: 'utf8'}).trim(),
    committedTree: execFileSync('git', ['rev-parse', 'HEAD^{tree}'], {cwd: repo, encoding: 'utf8'}).trim(),
    buildIdentity: projection.buildIdentity, node: process.version,
    rustc: execFileSync('rustc', ['--version'], {encoding: 'utf8'}).trim(),
    oracleSha256: hash(readFileSync(repo + '/out/angular-scope/oracle.json')),
    traceSha256: hash(readFileSync(repo + '/out/angular-scope/trace.json')),
  };
  report.completion = {templates: cases.length, oracleTemplates: oracleRows.length, traceTemplates: trace.length, agreements: results.reduce((n, r) => n + r.agreements, 0), refusals: results.reduce((n, r) => n + r.refusals.length, 0), productionProjection: true};
  writeFileSync(repo + '/out/angular-scope/report.json', json(report));
  console.log(`PASS differential ${cases.length} templates, manifest ${digest}`);
  return {cases, trace, oracleRows};
}
