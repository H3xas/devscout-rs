import {readFileSync} from 'node:fs';
import {requireThat} from './schema.mjs';

export function checkDocs(repo) {
  const resolution = readFileSync(repo + '/docs/explanation/resolution.md', 'utf8');
  for (const text of ['Angular 18.2.x, pinned to 18.2.10', 'first declaration', 'nearest view', 'initializer', '@empty', 'unparsed-expression', 'whole template']) requireThat(resolution.includes(text), 'missing documented rule: ' + text);
  for (const old of ['A `#ref` covers the whole template', 'scanned without the block\'s locals']) requireThat(!resolution.includes(old), 'stale scope claim');
  for (const path of ['docs/limitations.md', 'docs/reference/json-output.md', 'fixtures/angular-templates/README.md']) requireThat(readFileSync(repo + '/' + path, 'utf8').includes('18.2.10'), 'missing baseline in ' + path);
  console.log('PASS documented baseline, visibility and refusal rules');
}
export function checkCI(repo) {
  const workflow = readFileSync(repo + '/.github/workflows/angular-scope.yml', 'utf8');
  for (const text of ['npm ci --ignore-scripts', 'cargo fetch --locked', 'node --test bench/angular-scope/check.test.mjs', 'node bench/angular-scope/check.mjs --check', '--check-boundaries', '--check-parser-selection', '--check-versions', 'angular_boundaries_ac_5_', 'boundary-delivery.test.mjs', 'angular_scope_ac_6_', 'angular_expression_scope_ac_6_', 'angular_expression_scope_ac_4_ -- --ignored', "'release/**'"]) requireThat(workflow.includes(text), 'missing CI gate: ' + text);
  requireThat(!workflow.includes('continue-on-error'), 'oracle CI may not skip failure');
  for (const [name, version, license] of [['@angular/compiler', '18.2.10', 'MIT'], ['typescript', '5.5.4', 'Apache-2.0'], ['tslib', '2.9.1', '0BSD']]) {
    const pkg = JSON.parse(readFileSync(repo + '/bench/angular-scope/node_modules/' + name + '/package.json', 'utf8'));
    requireThat(pkg.version === version && pkg.license === license, 'dependency version/license policy: ' + name);
  }
  console.log('PASS locked compiler, offline comparison and production/cache CI wiring');
}
