import {mkdirSync, cpSync, readFileSync, writeFileSync, readdirSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {hash, json, requireThat} from './schema.mjs';

const repo = fileURLToPath(new URL('../..', import.meta.url));
const outputName = process.argv[2] ?? 'angular-scope-deliberate';
requireThat(/^[a-z0-9-]+$/.test(outputName), 'deliberate output name');
const root = repo + '/out/' + outputName;
mkdirSync(root);
mkdirSync(root + '/src');
cpSync(repo + '/src/ngtemplate.rs', root + '/src/ngtemplate.rs');
cpSync(repo + '/src/ngtemplate', root + '/src/ngtemplate', {recursive: true});
mkdirSync(root + '/fixtures/angular-templates', {recursive: true});
cpSync(repo + '/fixtures/angular-templates/quoted-entity-contexts.json', root + '/fixtures/angular-templates/quoted-entity-contexts.json');
writeFileSync(root + '/src/lib.rs', 'pub mod ngtemplate;\n');
writeFileSync(root + '/Cargo.toml', '[package]\nname="angular-scope-deliberate"\nversion="0.0.0"\nedition="2021"\n[dependencies]\nserde={version="=1.0.229",features=["derive"]}\nserde_json="=1.0.151"\n');
const sources = ['src/ngtemplate.rs', ...readdirSync(repo + '/src/ngtemplate').filter(n => n.endsWith('.rs')).map(n => 'src/ngtemplate/' + n)]
  .map(path => ({path, sha256: hash(readFileSync(repo + '/' + path))}));
const filter = '.filter(|entity| !read.explicit_this || entity.kind != "LetDeclaration")';
const specs = [
  ['collect-then-bind', 'scope.rs', filter, filter + '.filter(|entity| entity.span.start <= site.expression.start + read.start)', 'angular_scope_ac_4_let_forward_self_and_explicit_receiver'],
  ['view-boundaries', 'scope.rs', 'if tag.eq_ignore_ascii_case("ng-template") || tag.eq_ignore_ascii_case("ng-content") {\n            self.current = self.child();', 'if tag.eq_ignore_ascii_case("ng-template") || tag.eq_ignore_ascii_case("ng-content") {\n            self.current = 0;', 'angular_scope_ac_4_reference_views_and_first_declaration'],
  ['first-declaration', 'scope.rs', '.or_insert(entity);', '.and_modify(|entry| *entry = entity.clone()).or_insert(entity);', 'angular_scope_ac_4_declaration_identity_and_first_definition'],
  ['loop-declarations', 'blocks.rs', 'for name in CONTEXT {', 'for name in &CONTEXT[1..] {', 'angular_scope_ac_2_loop_expression_views_and_context'],
  ['loop-expression-views', 'scope.rs', 'for expression in block.outer {\n            self.site(expression, false, Interpolation);', 'for expression in block.outer {\n            self.site(expression, false, Interpolation);\n            self.sites.last_mut().unwrap().view = self.views.len();', 'angular_scope_ac_2_loop_expression_views_and_context'],
  ['conditional-branches', 'scope.rs', 'for declaration in block.declarations {\n            self.declare(declaration);', 'for declaration in block.declarations {\n            let child = self.current; self.current = parent; self.declare(declaration); self.current = child;', 'angular_scope_ac_3_conditional_branch_isolation'],
  ['let-initializer', 'scope.rs', filter, filter + '.filter(|entity| !(entity.kind == "LetDeclaration" && site.expression.start + read.start >= entity.span.start && site.expression.start + read.start < entity.span.end))', 'angular_scope_ac_4_let_forward_self_and_explicit_receiver'],
  ['reference-host-view', 'scope.rs', 'let name = attr\n                .name\n                .strip_prefix', 'if tag.eq_ignore_ascii_case("ng-template") { continue; }\n            let name = attr\n                .name\n                .strip_prefix', 'angular_scope_ac_4_reference_views_and_first_declaration'],
  ['explicit-this-let', 'scope.rs', filter, '', 'angular_scope_ac_4_let_forward_self_and_explicit_receiver'],
  ['non-declaring-containers', 'scope.rs', 'self.current = parent;\n        self.current = self.child();\n        for declaration in block.declarations', 'self.current = parent;\n        if !matches!(block.kind.as_str(), "case" | "default" | "defer" | "placeholder" | "loading" | "error") { self.current = self.child(); }\n        for declaration in block.declarations', 'angular_scope_ac_5_non_declaring_containers'],
];
const execute = (args, path) => {
  const result = spawnSync('cargo', ['test', '--offline', '--manifest-path', root + '/Cargo.toml', ...args], {cwd: repo, encoding: 'utf8', timeout: 180000});
  const output = (result.stdout ?? '') + (result.stderr ?? '');
  writeFileSync(root + '/' + path, output);
  return {status: result.status, signal: result.signal, output};
};
const baseline = execute(['--lib'], 'baseline.log');
requireThat(baseline.status === 0, 'deliberate baseline failed');
const outcomes = [];
for (const [rule, file, before, after, test] of specs) {
  const path = root + '/src/ngtemplate/' + file;
  const original = readFileSync(path, 'utf8');
  requireThat(original.split(before).length === 2, 'mutation anchor is not unique: ' + rule);
  const changed = original.replace(before, after);
  writeFileSync(path, changed);
  try {
    const name = 'ngtemplate::scope_tests::' + test;
    const build = execute(['--no-run', '--lib', name], rule + '-build.log');
    requireThat(build.status === 0, 'unviable deliberate mutation: ' + rule);
    const result = execute(['--lib', name, '--', '--exact', '--nocapture'], rule + '.log');
    const caught = result.status === 101 && result.signal === null && result.output.includes(name + ' ... FAILED') && result.output.includes('assertion');
    requireThat(caught, 'rule mutation did not fail its assertion: ' + rule);
    outcomes.push({rule, file: 'src/ngtemplate/' + file, beforeSha256: hash(original), mutantSha256: hash(changed), test: name, buildStatus: build.status, testStatus: result.status, outcome: 'caught', log: rule + '.log'});
    console.log('CAUGHT ' + rule + ' by ' + test);
  } finally {
    writeFileSync(path, original);
  }
}
writeFileSync(root + '/proof.json', json({schemaVersion: 1, baselineStatus: baseline.status, sources, outcomes}));
