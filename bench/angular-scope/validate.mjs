import {requireThat, unique} from './schema.mjs';

export function validateTrace(trace, cases, buildIdentity) {
  unique(trace, 'id');
  requireThat(/^[a-f0-9]{64}$/.test(buildIdentity), 'missing current build identity');
  requireThat(JSON.stringify(trace.map(r => r.id)) === JSON.stringify(cases.map(c => c.id)), 'trace completion/case set');
  for (const row of trace) requireThat(row.buildIdentity === buildIdentity, 'stale Rust trace');
}

export function validatePositiveRules(rules, results, oracleRows, trace) {
  requireThat(rules.schemaVersion === 1 && rules.rules.length === 10, 'visibility rule coverage');
  unique(rules.rules, 'id');
  for (const rule of rules.rules) {
    requireThat(rule.positiveCases.length > 0 && rule.test, 'rule needs positive evidence');
    for (const id of rule.positiveCases) {
      const result = results.find(r => r.id === id);
      const oracle = oracleRows.find(r => r.id === id);
      const actual = trace.find(r => r.id === id);
      requireThat(result && oracle && actual && result.agreements > 0 && oracle.diagnostics.length === 0 && actual.analysis.refusals.length === 0 && actual.analysis.occurrences.some(o => o.classification === 'entity'), `positive binding required for ${rule.id}: ${id}`);
    }
  }
}
