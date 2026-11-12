import {execFileSync} from 'node:child_process';
import {mkdtempSync, writeFileSync, mkdirSync, readFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {oracle} from './oracle.mjs';
import {loadCurrentCorpus} from './structural.mjs';
import {normalizeOracle} from './compare.mjs';
import {compiler, options, json, read, hash, requireThat} from './schema.mjs';

const recoveryIds = new Set(['boundary-unterminated-quote', 'boundary-unterminated-quote-newline', 'boundary-unterminated-interpolation']);

export function byteOffset(text, offset) {
  requireThat(Number.isInteger(offset) && offset >= 0 && offset <= text.length, 'invalid UTF-16 offset');
  requireThat(!(offset > 0 && offset < text.length && /[\uD800-\uDBFF]/.test(text[offset - 1]) && /[\uDC00-\uDFFF]/.test(text[offset])), 'split surrogate');
  return Buffer.byteLength(text.slice(0, offset));
}

export function normalizedBoundaryOracle(record, text) {
  const span = value => ({start: byteOffset(text, value.start), end: byteOffset(text, value.end)});
  const normalized = normalizeOracle(record, text);
  return {...normalized, outcome: record.diagnostics.length ? 'refused' : 'accepted',
    interpolations: record.interpolations.map(span),
    diagnostics: record.diagnostics.map(d => ({...d, ...span(d)})),
  };
}

export function grammarObservation(root, text) {
  const source = Buffer.from(text);
  requireThat(root && Number.isInteger(root.start) && Number.isInteger(root.end) && root.start >= 0 && root.end >= root.start && root.end <= source.length && typeof root.hasError === 'boolean' && /^\s*$/.test(source.subarray(0, root.start).toString()) && /^\s*$/.test(source.subarray(root.end).toString()), 'incomplete grammar root');
  const interpolations = [], errors = [];
  function visit(node) {
    requireThat(typeof node.kind === 'string' && Array.isArray(node.children) && Number.isInteger(node.start) && Number.isInteger(node.end) && node.start >= 0 && node.end >= node.start && node.end <= root.end && typeof node.error === 'boolean' && typeof node.missing === 'boolean', 'malformed grammar node');
    if (node.error || node.missing) errors.push({kind: node.kind, start: node.start, end: node.end, missing: node.missing});
    if (node.kind === 'interpolation') {
      const bytes = Buffer.from(text);
      requireThat(bytes.subarray(node.start, node.start + 2).toString() === '{{', 'grammar interpolation opening');
      if (bytes.subarray(node.end - 2, node.end).toString() === '}}') {
        const payload = bytes.subarray(node.start + 2, node.end - 2).toString();
        const start = node.start + 2 + Buffer.byteLength(payload) - Buffer.byteLength(payload.trimStart());
        interpolations.push({start, end: start + Buffer.byteLength(payload.trim())});
      }
    }
    node.children.forEach(visit);
  }
  visit(root);
  requireThat(root.hasError === (errors.length > 0), 'grammar error accounting');
  return {interpolations, errors};
}

export function boundaryDifferences(expected, actual, refused) {
  if (expected.outcome === 'refused') return refused && !actual.length ? [] : ['baseline-refusal-not-preserved'];
  const differences = [];
  if (refused) differences.push('unexpected-refusal');
  if (expected.interpolations.length !== actual.length || expected.interpolations.some((s, i) => s.start !== actual[i]?.start || s.end !== actual[i]?.end)) differences.push('interpolation-spans');
  return differences;
}

export function evaluateBoundaries(root, binary) {
  requireThat(binary, 'candidate binary required');
  const corpus = loadCurrentCorpus(root);
  const repo = fileURLToPath(new URL('../..', import.meta.url));
  const temporary = mkdtempSync(join(tmpdir(), 'angular-boundaries-'));
  const input = join(temporary, 'cases.json'), output = join(temporary, 'trace.json');
  writeFileSync(input, json(corpus.cases));
  execFileSync('cargo', ['test', '--offline', '--locked', '--lib', 'ngtemplate::oracle_tests::angular_scope_current_trace', '--', '--ignored', '--exact'], {
    cwd: repo, stdio: 'inherit', env: {...process.env, ANGULAR_SCOPE_INPUT: input, ANGULAR_SCOPE_OUTPUT: output},
  });
  const trace = read(output);
  const raw = execFileSync(binary, [], {input: corpus.cases.map(c => JSON.stringify({id: c.id, source: c.template})).join('\n') + '\n', encoding: 'utf8', maxBuffer: 64 * 1024 * 1024});
  const candidate = raw.trimEnd().split('\n').map(line => JSON.parse(line));
  for (const rows of [trace, candidate]) requireThat(JSON.stringify(rows.map(r => r.id)) === JSON.stringify(corpus.cases.map(c => c.id)), 'boundary completion/case order');
  const rows = corpus.cases.map((c, i) => {
    const expected = normalizedBoundaryOracle(oracle(c, root), c.template);
    const grammar = grammarObservation(candidate[i].grammar, c.template);
    const scanner = trace[i];
    requireThat(Array.isArray(scanner.interpolations) && Array.isArray(scanner.analysis.refusals), 'missing scanner spans/refusals');
    const scannerRefused = scanner.analysis.refusals.length > 0 || (scanner.analysis.scan.gaps?.length ?? 0) > 0;
    const refusalEvidence = scanner.analysis.refusals.some(r => scanner.analysis.occurrences.some(o => o.start >= r.span.start && o.start < r.span.end));
    const scannerDifferences = boundaryDifferences(expected, scannerRefused ? [] : scanner.interpolations, scannerRefused);
    if (refusalEvidence) scannerDifferences.push('evidence-from-refused-region');
    return {id: c.id, group: c.group, scoringGroup: recoveryIds.has(c.id) ? 'recovery' : ['mixed', 'version'].includes(c.group) ? c.group : 'conformance', source: c.source, origin: c.origin, templateSha256: hash(c.template), oracle: expected, scanner,
      candidate: grammar,
      scannerDifferences,
      candidateDifferences: boundaryDifferences(expected, grammar.errors.length ? [] : grammar.interpolations, grammar.errors.length > 0),
    };
  });
  const groups = {};
  for (const row of rows) {
    const group = groups[row.scoringGroup] ??= {templates: 0, scannerDisagreements: 0, candidateDisagreements: 0};
    group.templates++;
    group.scannerDisagreements += Number(row.scannerDifferences.length > 0);
    group.candidateDisagreements += Number(row.candidateDifferences.length > 0);
  }
  const report = {schemaVersion: 1, compiler, options, manifestDigest: corpus.digest, frozenManifestDigest: corpus.frozenDigest,
    corpus: {revision: corpus.revision, sources: read(root + '/corpus/manifest.json').sources, revisions: read(root + '/corpus/manifest.json').revisions},
    metric: 'templates with interpolation-span or acceptance/refusal disagreement; whole-template conservative refusal',
    candidateBindingIdentity: 'unrepresented; grammar is not a binding adapter',
    candidateRefusalPolicy: 'whole-template on ERROR/missing; baseline-version filtering absent',
    candidate: {grammar: 'tree-sitter-angular-html', requiredVersion: '1.0.0', requiredRuntime: '0.27.0', versionProvenance: 'caller-provisioned; verify archive and Cargo lock separately', binarySha256: hash(readFileSync(binary))},
    head: execFileSync('git', ['rev-parse', 'HEAD'], {cwd: repo, encoding: 'utf8'}).trim(),
    tree: execFileSync('git', ['rev-parse', 'HEAD^{tree}'], {cwd: repo, encoding: 'utf8'}).trim(),
    node: process.version, groups, rows,
  };
  report.recovery = rows.filter(r => recoveryIds.has(r.id)).map(r => {
    const c = corpus.cases.find(c => c.id === r.id);
    const later = Buffer.from(c.template).indexOf(Buffer.from('later'));
    return {id: r.id, scannerLater: r.scanner.analysis.scan.reads?.filter(read => read.name === 'later').length ?? 0,
      scannerGaps: r.scanner.analysis.scan.gaps?.length ?? 0,
      candidateLaterWithConservativeRefusal: later >= 0 && !r.candidate.errors.length && r.candidate.interpolations.some(s => s.start <= later && s.end >= later + 5),
    };
  });
  mkdirSync(repo + '/out/angular-boundaries', {recursive: true});
  writeFileSync(repo + '/out/angular-boundaries/report.json', json(report));
  writeFileSync(repo + '/out/angular-boundaries/candidate.jsonl', raw);
  console.log(json({templates: rows.length, groups, manifestDigest: corpus.digest, candidateBindingIdentity: report.candidateBindingIdentity}));
  return report;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { evaluateBoundaries(fileURLToPath(new URL('.', import.meta.url)), process.argv[2]); }
  catch (error) { console.error('FAIL ' + error.message); process.exitCode = 1; }
}
