import {mkdtempSync, mkdirSync, writeFileSync, readFileSync, readdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {execFileSync} from 'node:child_process';
import {requireThat} from './schema.mjs';

const sorted = values => [...new Set(values)].sort();
export function checkProjection(repo, cases, trace) {
  const scratch = mkdtempSync(join(tmpdir(), 'angular-projection-'));
  const home = join(scratch, 'home');
  const work = join(scratch, 'repo');
  mkdirSync(home); mkdirSync(work);
  const env = {...process.env, HOME: home, SCOUT_REGISTRY: join(home, 'registry.json'), SCOUT_CONTENT_DB: join(home, 'content.db')};
  const binary = resolve(repo, process.env.CARGO_TARGET_DIR || 'target', 'debug/devscout');
  const run = args => execFileSync(binary, args, {cwd: work, env, encoding: 'utf8'});
  const expectedEdges = [];
  const expectedRows = [];
  cases.forEach((c, i) => {
    const reads = trace[i].analysis.scan.reads ?? [];
    const gaps = trace[i].analysis.scan.gaps ?? [];
    const fields = sorted(reads.map(r => r.name).concat(trace[i].analysis.occurrences.map(o => o.name)))
      .filter(n => /^[a-zA-Z_$][a-zA-Z0-9_$]*$/.test(n)).map(n => `${n} = null;`).join('\n');
    const html = `external-${i}.html`;
    const external = `external-${i}.ts`;
    writeFileSync(join(work, html), c.template);
    writeFileSync(join(work, external), `import {Component} from '@angular/core';\n@Component({templateUrl: './${html}'})\nexport class All${i} { ${fields} }\n@Component({templateUrl: './${html}'})\nexport class None${i} {}\n`);
    for (const r of reads) {
      expectedEdges.push(`${html}:${r.line}:${external}#All${i}:${r.name}`);
      expectedRows.push(`${html}:${r.line}:unknown-member`);
    }
    for (const g of gaps) expectedRows.push(`${html}:${g.line}:${g.reason}`);
    for (const present of [true, false]) {
      const file = `inline-${i}-${present}.ts`;
      const owner = `Inline${i}${present ? 'All' : 'None'}`;
      const literal = c.template.replaceAll('\\', '\\\\').replaceAll('`', '\\`').replaceAll('${', '\\${');
      writeFileSync(join(work, file), `import {Component} from '@angular/core';\n@Component({template: \`${literal}\`})\nexport class ${owner} { ${present ? fields : ''} }\n`);
      for (const r of reads) {
        if (present) expectedEdges.push(`${file}:${r.line + 1}:${file}#${owner}:${r.name}`);
        else expectedRows.push(`${file}:${r.line + 1}:unknown-member`);
      }
      for (const g of gaps) expectedRows.push(`${file}:${g.line + 1}:${g.reason}`);
    }
  });
  run(['init', '--no-hooks', '--no-map']);
  run(['map', '.']);
  const graph = JSON.parse(readFileSync(join(work, '.scout/graph/graph.json')));
  const actualEdges = graph.edges.filter(e => e.kind === 'uses-member' && /^(external|inline)-/.test(e.from_file))
    .map(e => `${e.from_file}:${e.from_line}:${e.to}:${e.member}`);
  const actualRows = graph.template_unsupported.map(r => `${r.file}:${r.line}:${r.reason}`);
  requireThat(JSON.stringify(sorted(actualEdges)) === JSON.stringify(sorted(expectedEdges)), `component projection edges differ: ${scratch}`);
  requireThat(JSON.stringify(sorted(actualRows)) === JSON.stringify(sorted(expectedRows)), `component projection diagnostics differ: ${scratch}`);
  const before = readFileSync(join(work, '.scout/graph/graph.json'));
  run(['map', '.']);
  const warm = JSON.parse(readFileSync(join(work, '.scout/graph/graph.json')));
  requireThat(JSON.stringify(warm.edges) === JSON.stringify(graph.edges) && JSON.stringify(warm.template_unsupported) === JSON.stringify(graph.template_unsupported), 'warm projection changed');
  console.log(`PASS inline/external/shared projection ${cases.length} templates, ${sorted(actualEdges).length} edges, ${sorted(actualRows).length} diagnostic rows; cold/warm`);
  const cache = JSON.parse(readFileSync(join(work, '.scout/graph/' + readdirSync(join(work, '.scout/graph')).find(n => /^fragments-v\d+\.json$/.test(n)))));
  return {scratch, graphBytes: before.length, buildIdentity: cache.build_identity};
}
