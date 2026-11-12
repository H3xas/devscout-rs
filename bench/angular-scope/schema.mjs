import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';

export const version = 1;
export const compiler = '18.2.10';
export const base = '7203cda3430d9535f3f4d031363f982b68037b14';
export const options = {preserveWhitespaces: true};
export const hash = value => createHash('sha256').update(value).digest('hex');
export const read = path => JSON.parse(readFileSync(path, 'utf8'));
export const json = value => JSON.stringify(value, null, 2) + '\n';
export function requireThat(test, message) {
  if (!test) throw new Error(message);
}
export function unique(rows, key) {
  const seen = new Set();
  for (const row of rows) {
    const value = row[key];
    requireThat(typeof value === 'string' && value.length && !seen.has(value), `duplicate/missing ${key}: ${value}`);
    seen.add(value);
  }
}
export function loadCorpus(root) {
  const manifest = read(root + '/corpus/manifest.json');
  requireThat(manifest.schemaVersion === version && manifest.compiler === compiler, 'manifest version');
  requireThat(JSON.stringify(manifest.options) === JSON.stringify(options), 'compiler options');
  const lock = read(root + '/package-lock.json');
  requireThat(lock.packages['node_modules/@angular/compiler'].version === compiler && lock.packages['node_modules/@angular/compiler'].integrity === manifest.compilerIntegrity, 'compiler lock integrity');
  unique(manifest.sources, 'path');
  for (const path of ['sources/binding_spec.ts', 'sources/material-select.html', 'sources/zorro-select.ts', 'sources/boundaries.json']) requireThat(manifest.sources.some(s => s.path === path), 'missing corpus source: ' + path);
  for (const source of manifest.sources) {
    requireThat(/^(sources|LICENSES)\/[a-zA-Z0-9_.-]+$/.test(source.path), 'source path');
    requireThat(hash(readFileSync(root + '/corpus/' + source.path)) === source.sha256, `source hash: ${source.path}`);
  }
  const bytes = readFileSync(root + '/corpus/cases.json');
  requireThat(hash(bytes) === manifest.casesSha256, 'cases hash');
  const cases = JSON.parse(bytes);
  for (const c of cases) requireThat(typeof c.template === 'string' && Array.isArray(c.forms) && c.origin && c.group, 'case shape');
  unique(cases, 'id');
  requireThat(cases.length === manifest.caseCount, 'case count');
  for (const source of ['upstream', 'generated', 'material', 'zorro', 'boundaries']) {
    requireThat(cases.some(c => c.source === source), `missing source ${source}`);
  }
  for (const form of ['for', 'if', 'let', 'ref', 'containers', 'structural', 'boundaries']) {
    requireThat(cases.some(c => c.forms.includes(form)), `zero form ${form}`);
  }
  return {manifest, cases, digest: hash(readFileSync(root + '/corpus/manifest.json'))};
}
