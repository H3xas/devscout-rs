import {readFileSync} from 'node:fs';
import {resolve, dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {hash, read, requireThat, unique} from './schema.mjs';

export function validateDeliberate(proof, rules) {
  requireThat(proof.schemaVersion === 1 && proof.baselineStatus === 0 && Array.isArray(proof.sources) && Array.isArray(proof.outcomes), 'malformed mutation proof');
  unique(proof.outcomes, 'rule');
  requireThat(proof.outcomes.length === rules.rules.length, 'missing mutation rule');
  for (const rule of rules.rules) {
    const outcome = proof.outcomes.find(o => o.rule === rule.id);
    requireThat(outcome && outcome.outcome === 'caught' && outcome.buildStatus === 0 && outcome.testStatus === 101 && outcome.test === 'ngtemplate::scope_tests::' + rule.test && outcome.beforeSha256 !== outcome.mutantSha256, 'uncaught/unviable rule mutation: ' + rule.id);
  }
}

export function checkMutations(root, directory) {
  requireThat(directory, 'mutation evidence directory required');
  const repo = fileURLToPath(new URL('../..', import.meta.url));
  const evidence = resolve(directory);
  const index = read(evidence + '/proof-index.json');
  requireThat(index.schemaVersion === 1 && Array.isArray(index.runs) && index.runs.length, 'mutation run index');
  const parent = dirname(evidence);
  const attempts = new Map();
  const digests = {};
  let generated = 0;
  for (const run of index.runs) {
    requireThat(/^[a-z0-9-]+$/.test(run), 'mutation run path');
    const runRoot = parent + '/' + run;
    const identity = read(runRoot + '-harness/source-identity.json');
    for (const source of identity.sources.filter(s => !s.path.endsWith('tests.rs'))) requireThat(hash(readFileSync(repo + '/' + source.path)) === source.sha256, 'stale mutation source: ' + source.path);
    const native = read(runRoot + '/mutants.out/outcomes.json');
    digests[run] = hash(readFileSync(runRoot + '/mutants.out/outcomes.json'));
    const inventory = read(runRoot + '/mutants.out/mutants.json');
    requireThat(Array.isArray(inventory) && inventory.length > 0 && Array.isArray(native.outcomes), 'malformed generated outcomes');
    unique(inventory, 'name');
    const baselines = native.outcomes.filter(o => o.scenario === 'Baseline');
    requireThat(baselines.length === 1 && baselines[0].summary === 'Success', 'mutation baseline did not pass');
    const mutants = native.outcomes.filter(o => typeof o.scenario === 'object');
    requireThat(mutants.length === inventory.length, 'incomplete mutation run');
    for (const outcome of mutants) {
      const mutant = outcome.scenario.Mutant;
      requireThat(inventory.some(m => m.name === mutant.name) && ['CaughtMutant', 'MissedMutant', 'Unviable', 'Timeout'].includes(outcome.summary), 'unknown mutant outcome');
      attempts.set(mutant.name, {...outcome, runRoot});
      requireThat(typeof outcome.log_path === 'string' && readFileSync(runRoot + '/mutants.out/' + outcome.log_path).length > 0, 'missing generated mutation log');
    }
    generated += inventory.length;
  }
  requireThat([...attempts.values()].some(o => o.scenario.Mutant.file === 'src/ngtemplate/scope.rs'), 'required scope mutation run missing');
  const inspection = read(evidence + '/inspection.json');
  requireThat(inspection.schemaVersion === 1 && Array.isArray(inspection.items), 'mutation inspection missing');
  requireThat(JSON.stringify(inspection.outcomesDigests) === JSON.stringify(digests), 'stale mutation inspection');
  unique(inspection.items, 'name');
  const counts = {caught: 0, missed: 0, timeout: 0, unviable: 0};
  for (const [name, outcome] of attempts) {
    if (outcome.summary === 'CaughtMutant') { counts.caught++; continue; }
    const entry = inspection.items.find(e => e.name === name);
    requireThat(entry && entry.explanation && entry.evidence && ['equivalent', 'safe-refusal-threshold', 'outside-owned-grammar', 'span-extension', 'timeout', 'unviable'].includes(entry.disposition), 'unexplained surviving mutation: ' + name);
    if (outcome.summary === 'MissedMutant') counts.missed++;
    else if (outcome.summary === 'Timeout') counts.timeout++;
    else counts.unviable++;
  }
  requireThat(/^[a-z0-9-]+$/.test(index.deliberate), 'deliberate evidence path');
  const deliberateRoot = parent + '/' + index.deliberate;
  const proof = read(deliberateRoot + '/proof.json');
  validateDeliberate(proof, read(root + '/rules.json'));
  for (const source of proof.sources.filter(s => !s.path.endsWith('tests.rs'))) requireThat(hash(readFileSync(repo + '/' + source.path)) === source.sha256, 'stale deliberate source');
  for (const outcome of proof.outcomes) {
    const log = readFileSync(deliberateRoot + '/' + outcome.log, 'utf8');
    requireThat(log.includes(outcome.test + ' ... FAILED') && log.includes('assertion'), 'missing failing rule assertion');
  }
  console.log(`PASS mutation evidence: ${generated} generated attempts, ${JSON.stringify(counts)}, ${proof.outcomes.length} caught deliberate visibility rules; non-caught outcomes are not counted as caught`);
}
