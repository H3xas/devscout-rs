import {cpSync, mkdirSync, writeFileSync, readFileSync, readdirSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {hash, json, requireThat} from './schema.mjs';

const repo = fileURLToPath(new URL('../..', import.meta.url));
const runName = process.argv[2] ?? 'angular-scope-mutants';
requireThat(/^[a-z0-9-]+$/.test(runName), 'mutation output name');
const target = repo + '/out/' + runName + '-harness';
mkdirSync(target + '/src', {recursive: true});
cpSync(repo + '/src/ngtemplate.rs', target + '/src/ngtemplate.rs');
cpSync(repo + '/src/ngtemplate', target + '/src/ngtemplate', {recursive: true});
writeFileSync(target + '/src/lib.rs', 'pub mod ngtemplate;\n');
writeFileSync(target + '/Cargo.toml', '[package]\nname="angular-scope-mutation-harness"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nserde={version="=1.0.229",features=["derive"]}\nserde_json="=1.0.151"\n');
const files = ['src/ngtemplate.rs', ...readdirSync(repo + '/src/ngtemplate').filter(n => n.endsWith('.rs')).map(n => 'src/ngtemplate/' + n)];
const sources = files.map(path => {
  const sha256 = hash(readFileSync(repo + '/' + path));
  requireThat(hash(readFileSync(target + '/' + path)) === sha256, 'mutation source copy changed');
  return {path, sha256};
});
writeFileSync(target + '/source-identity.json', json({schemaVersion: 1, sources}));
execFileSync('cargo', ['generate-lockfile', '--offline', '--manifest-path', target + '/Cargo.toml'], {cwd: repo, stdio: 'inherit'});
const modules = process.argv[3] ? process.argv[3].split(',') : ['scope', 'blocks', 'markup', 'expr', 'entities', 'syntax', 'micro'];
requireThat(modules.every(name => ['scope', 'blocks', 'markup', 'expr', 'entities', 'syntax', 'micro'].includes(name)), 'mutation modules');
const args = ['mutants', '--manifest-path', target + '/Cargo.toml', ...modules.flatMap(name => ['--file', 'src/ngtemplate/' + name + '.rs']), '--output', repo + '/out/' + runName, '--jobs', '4', '--timeout', '10', '--build-timeout', '120', '--cargo-arg=--offline', '--', '--lib'];
if (process.argv[4]) args.splice(args.indexOf('--'), 0, '--re', readFileSync(process.argv[4], 'utf8').trim());
writeFileSync(target + '/source-identity.json', json({schemaVersion: 1, sources, modules, command: ['cargo', ...args]}));
execFileSync('cargo', args, {cwd: repo, stdio: 'inherit'});
