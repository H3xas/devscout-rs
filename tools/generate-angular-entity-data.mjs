import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { runInNewContext } from 'node:vm';

const pin = '32f42c775c15e3e99f63800c89c7ed3f72cac58019e7925625d32f0dc0fd756d';
const digest = '46e5c519dfb0b7ec46784bcfeb503522a1494cd5b80d40b1f35fb8f8f351d4fe';
const args = process.argv.slice(2);
const check = args.includes('--check');
const files = args.filter(a => a !== '--check');
if (files.length !== 1) throw new Error('usage: node tools/generate-angular-entity-data.mjs [--check] compiler.mjs');
const source = readFileSync(files[0]);
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
if (hash(source) !== pin) throw new Error('Angular 18.2.14 compiler hash mismatch');
const match = /const NAMED_ENTITIES = (\{[\s\S]*?\n\});/.exec(source.toString());
if (!match) throw new Error('named table missing');
const table = runInNewContext(`(${match[1]})`, {}, { timeout: 1000 });
table.ngsp = '\ue500';
const entries = Object.entries(table).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
if (entries.length !== 2126 || hash(JSON.stringify(entries) + '\n') !== digest) throw new Error('named table mismatch');
const rust = s => '"' + [...s].map(c => `\\u{${c.codePointAt(0).toString(16)}}`).join('') + '"';
const directory = new URL('../src/ngtemplate/entity_names/', import.meta.url);
if (!check) mkdirSync(directory, { recursive: true });
for (let i = 0; i < entries.length; i += 600) {
  const rows = entries.slice(i, i + 600).map(([name, value]) => `    ("${name}", ${rust(value)}),`).join('\n');
  const bytes = `pub(super) const ENTRIES: &[(&str, &str)] = &[\n${rows}\n];\n`;
  const path = new URL(`part${i / 600 + 1}.rs`, directory);
  if (check) {
    if (readFileSync(path, 'utf8') !== bytes) throw new Error(`generated data differs: ${path.pathname}`);
  } else writeFileSync(path, bytes);
}
console.log(`${check ? 'checked' : 'generated'} 2126 Angular 18.2.14 names; canonical sha256 ${digest}`);
