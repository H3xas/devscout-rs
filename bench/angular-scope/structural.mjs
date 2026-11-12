import {readFileSync} from 'node:fs';
import {hash, requireThat, unique, loadCorpus} from './schema.mjs';

export const structuralCases = [
  'alias-self', 'iterable-track', 'multiline-track', 'context-exports',
  'let-export', 'whitespace-let', 'multiple-exports', 'alias-prefix',
  'template-input', 'template-event', 'template-reordered', 'template-export',
  'shorthand-host', 'visible-reference', 'template-reference', 'outer-local',
  'nested-restoration', 'template-nested', 'event-and-keyed-this', 'template-event-local',
];

export function loadCurrentCorpus(root) {
  const frozen = loadCorpus(root);
  const manifestBytes = readFileSync(root + '/corpus/structural-manifest.json');
  const manifest = JSON.parse(manifestBytes);
  requireThat(manifest.schemaVersion === 1 && manifest.revision === 2, 'structural corpus revision');
  requireThat(manifest.baseManifestDigest === frozen.digest, 'structural frozen cohort');
  const bytes = readFileSync(root + '/corpus/structural.json');
  requireThat(hash(bytes) === manifest.casesSha256, 'structural cases hash');
  const added = JSON.parse(bytes);
  requireThat(added.length === structuralCases.length && manifest.caseCount === added.length, 'structural case count');
  requireThat(JSON.stringify(added.map(c => c.id)) === JSON.stringify(structuralCases.map(id => 'structural-' + id)), 'missing structural case');
  for (const c of added) requireThat(typeof c.template === 'string' && c.template.length && c.forms.includes('structural') && c.source === 'structural' && c.group === 'scope' && c.origin?.transform === 'identity', 'structural case shape');
  const cases = [...frozen.cases, ...added];
  unique(cases, 'id');
  return {cases, digest: hash(frozen.digest + hash(manifestBytes)), frozenDigest: frozen.digest, revision: manifest.revision};
}

export function validateStructural(results, oracleRows, trace) {
  for (const id of structuralCases.map(id => 'structural-' + id)) {
    const result = results.find(r => r.id === id);
    const oracle = oracleRows.find(r => r.id === id);
    const actual = trace.find(r => r.id === id);
    requireThat(result && oracle && actual && !result.differences.length && !oracle.diagnostics.length && !actual.analysis.refusals.length, 'structural positive rule: ' + id);
  }
}
