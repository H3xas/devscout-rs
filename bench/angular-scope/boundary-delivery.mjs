import {execFileSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {compare} from './compare.mjs';
import {readFileSync, writeFileSync, mkdirSync, mkdtempSync} from 'node:fs';
import {isDeepStrictEqual} from 'node:util';
import {fileURLToPath} from 'node:url';
import {compiler, options, read, json, hash, requireThat} from './schema.mjs';
import {loadCurrentCorpus} from './structural.mjs';
import {oracle} from './oracle.mjs';
import {normalizedBoundaryOracle, boundaryDifferences} from './boundaries.mjs';
import {originalLiteral, literalMap} from './source-origins.mjs';
import {checkCurrent} from './current.mjs';

const same = isDeepStrictEqual;
const recovery = new Set(['boundary-unterminated-quote', 'boundary-unterminated-quote-newline']);
export const selectionDigest = '2eef446a4f5ed5cf1974fd9f87b566289c528ccbe0564b253f86a8f2112e7842';

export function validateSelection(report, corpus) {
  requireThat(report?.schemaVersion === 1 && report.compiler === compiler && same(report.options, options), 'selection compiler/options');
  requireThat(report.manifestDigest === corpus.digest && report.frozenManifestDigest === corpus.frozenDigest, 'selection corpus identity');
  requireThat(report.head === '56578d9d0c5f2fe0fdc0b6d5939aaffde05f92ab' && report.tree === '5f310c789c68ca4b0f788b319dd5de66b54ee69a', 'selection source ref');
  requireThat(report.candidate?.grammar === 'tree-sitter-angular-html' && report.candidate.requiredVersion === '1.0.0' && report.candidate.requiredRuntime === '0.27.0' && /^[a-f0-9]{64}$/.test(report.candidate.binarySha256), 'selection candidate provenance');
  requireThat(report.metric === 'templates with interpolation-span or acceptance/refusal disagreement; whole-template conservative refusal', 'selection metric');
  requireThat(report.candidateBindingIdentity === 'unrepresented; grammar is not a binding adapter' && report.candidateRefusalPolicy === 'whole-template on ERROR/missing; baseline-version filtering absent', 'selection missing adapter evidence');
  requireThat(corpus.cases.length === 171 && Array.isArray(report.rows) && same(report.rows.map(r => r.id), corpus.cases.map(c => c.id)), 'selection complete case set');
  const groups = {};
  for (const [i, row] of report.rows.entries()) {
    const c = corpus.cases[i];
    requireThat(row.templateSha256 === hash(c.template) && row.source === c.source && same(row.origin, c.origin), 'selection source identity');
    const groupName = ['boundary-unterminated-quote', 'boundary-unterminated-quote-newline', 'boundary-unterminated-interpolation'].includes(c.id) ? 'recovery' : ['mixed', 'version'].includes(c.group) ? c.group : 'conformance';
    requireThat(row.scoringGroup === groupName && Array.isArray(row.oracle?.interpolations) && Array.isArray(row.oracle?.diagnostics) && ['accepted', 'refused'].includes(row.oracle.outcome), 'selection oracle/group');
    const scanner = row.scanner, candidate = row.candidate;
    requireThat(Array.isArray(scanner?.interpolations) && Array.isArray(scanner?.analysis?.refusals) && Array.isArray(scanner?.analysis?.occurrences) && scanner.analysis.scan && Array.isArray(candidate?.interpolations) && Array.isArray(candidate?.errors), 'selection observations missing');
    for (const spans of [row.oracle.interpolations, scanner.interpolations, candidate.interpolations, scanner.analysis.refusals.map(r => r.span), candidate.errors]) {
      for (const span of spans) requireThat(Number.isInteger(span?.start) && Number.isInteger(span.end) && span.start >= 0 && span.end >= span.start && span.end <= Buffer.byteLength(c.template), 'selection malformed span');
    }
    const refused = scanner.analysis.refusals.length > 0 || (scanner.analysis.scan.gaps?.length ?? 0) > 0;
    const scannerDifferences = boundaryDifferences(row.oracle, refused ? [] : scanner.interpolations, refused);
    if (scanner.analysis.refusals.some(r => scanner.analysis.occurrences.some(o => o.start >= r.span.start && o.start < r.span.end))) scannerDifferences.push('evidence-from-refused-region');
    const candidateDifferences = boundaryDifferences(row.oracle, candidate.errors.length ? [] : candidate.interpolations, candidate.errors.length > 0);
    requireThat(same(row.scannerDifferences, scannerDifferences) && same(row.candidateDifferences, candidateDifferences), 'selection raw differences');
    const group = groups[groupName] ??= {templates: 0, scannerDisagreements: 0, candidateDisagreements: 0};
    group.templates++;
    group.scannerDisagreements += Number(scannerDifferences.length > 0);
    group.candidateDisagreements += Number(candidateDifferences.length > 0);
  }
  requireThat(same(groups, report.groups), 'selection recomputed counts');
  requireThat(groups.conformance.templates === 161 && groups.conformance.scannerDisagreements === 13 && groups.conformance.candidateDisagreements === 19, 'selection pinned counts');
  const recoveryRows = report.rows.filter(r => r.scoringGroup === 'recovery');
  requireThat(same(report.recovery?.map(r => r.id), recoveryRows.map(r => r.id)), 'selection recovery case set');
  for (const row of recoveryRows) requireThat(!(row.scanner.analysis.scan.reads ?? []).some(r => r.name === 'later') && row.scanner.analysis.scan.gaps?.length === 1 && row.candidate.errors.length > 0, 'selection raw recovery evidence');
  requireThat(Array.isArray(report.recovery) && report.recovery.length === 3 && report.recovery.every(r => r.scannerLater === 0 && r.scannerGaps === 1 && r.candidateLaterWithConservativeRefusal === false), 'selection recovery failure');
  const strictImprovement = groups.conformance.candidateDisagreements < groups.conformance.scannerDisagreements;
  const safeAdapter = false;
  return {selected: strictImprovement && safeAdapter ? 'candidate' : 'current-scanner', strictImprovement, safeAdapter, groups};
}

export function checkParserSelection(root) {
  const bytes = readFileSync(root + '/boundary-selection.json');
  requireThat(hash(bytes) === selectionDigest, 'selection artifact digest');
  const corpus = loadCurrentCorpus(root), report = JSON.parse(bytes);
  const result = validateSelection(report, corpus);
  for (const [i, c] of corpus.cases.entries()) requireThat(same(normalizedBoundaryOracle(oracle(c, root), c.template), report.rows[i].oracle), 'selection live oracle reproduction: ' + c.id);
  requireThat(result.selected === 'current-scanner', 'selection rule');
  console.log('PASS parser selection current-scanner: 13/161 versus 19/161; candidate recovery/filter/binding adapter absent');
  return report;
}

export function inlineOrigin(template) {
  const prefix = 'const template = "';
  const offsets = [], raw = [];
  let size = Buffer.byteLength(prefix);
  for (const c of template) {
    const encoded = JSON.stringify(c).slice(1, -1);
    for (let i = 0; i < Buffer.byteLength(c); i++) offsets.push(size + i);
    size += Buffer.byteLength(encoded);
    raw.push(encoded);
  }
  offsets.push(size);
  return {source: prefix + raw.join('') + '";', offset: at => {
    requireThat(Number.isInteger(at) && at >= 0 && at < offsets.length, 'origin offset');
    return offsets[at];
  }};
}

export function mappedAnalysis(analysis, origin) {
  const value = structuredClone(analysis);
  const span = s => {s.start = origin.offset(s.start); s.end = origin.offset(s.end);};
  for (const o of value.occurrences) {span(o); o.line = origin.line?.(o.line) ?? 1; if (o.target) span(o.target.span);}
  for (const r of value.refusals) {span(r.span); r.line = origin.line?.(r.line) ?? 1;}
  for (const r of value.scan.reads ?? []) r.line = origin.line?.(r.line) ?? 1;
  for (const g of value.scan.gaps ?? []) g.line = origin.line?.(g.line) ?? 1;
  return value;
}

export function checkBoundaries(root) {
  const selected = checkParserSelection(root);
  const {cases, trace, oracleRows} = checkCurrent(root, {origins: true});
  const rows = cases.map((c, i) => {
    const row = trace[i], expected = normalizedBoundaryOracle(oracleRows[i], c.template);
    const source = originalLiteral(c, root);
    if (source) {
      const map = literalMap(source, c.template);
      requireThat(same(row.sourceInline?.origin, source) && same(row.sourceInline?.analysis, mappedAnalysis(row.analysis, map)), 'vendored original source spans/lines: ' + c.id);
      requireThat(same(row.sourceInline.interpolations, row.interpolations.map(s => ({start: map.offset(s.start), end: map.offset(s.end)}))), 'vendored original interpolation spans: ' + c.id);
    }
    const origin = inlineOrigin(c.template);
    requireThat(row.inline?.source === origin.source && same(row.inline.analysis, mappedAnalysis(row.analysis, origin)), 'original inline occurrence/refusal/target spans: ' + c.id);
    const spans = row.interpolations.map(s => ({start: origin.offset(s.start), end: origin.offset(s.end)}));
    requireThat(same(row.inline.interpolations, spans), 'original inline interpolation spans: ' + c.id);
    const refused = row.analysis.refusals.length > 0;
    const differences = boundaryDifferences(expected, refused ? [] : row.interpolations, refused);
    const historical = selected.rows[i];
    if (recovery.has(c.id)) {
      requireThat(row.analysis.scan.gaps?.length === 1 && row.analysis.refusals.length === 1 && row.analysis.scan.reads?.length === 1 && row.analysis.scan.reads[0].name === 'later', 'bounded recovery exception: ' + c.id);
      requireThat(row.analysis.refusals[0].span.end <= row.analysis.occurrences[0].start, 'recovery refusal overlaps evidence');
    } else {
      requireThat(same(differences, historical.scannerDifferences), 'unexplained boundary difference: ' + c.id);
    }
    if (!refused) requireThat(same(row.interpolations, expected.interpolations), 'exact interpolation spans: ' + c.id);
    return {id: c.id, source: c.source, origin: c.origin, expected, scanner: row, differences, disposition: recovery.has(c.id) ? 'named recovery exception' : differences.length ? 'individual shared-ledger refusal' : 'agreement'};
  });
  const repo = fileURLToPath(new URL('../..', import.meta.url));
  mkdirSync(repo + '/out/angular-boundaries', {recursive: true});
  writeFileSync(repo + '/out/angular-boundaries/delivery.json', json({compiler, options, selectionDigest, templates: rows.length, rows}));
  checkRecovery(root, repo);
  console.log(`PASS boundaries ${rows.length} templates: original external/escaped inline byte spans, targets and individual refusals; two named recovery exceptions`);
}

export function checkVersions(root) {
  const report = checkParserSelection(root);
  const {trace} = checkCurrent(root);
  const versions = report.rows.filter(r => r.scoringGroup === 'version');
  for (const row of versions) {
    const current = trace.find(r => r.id === row.id);
    requireThat(current && (current.analysis.refusals.length > 0) === (row.oracle.outcome === 'refused'), 'live version refusal: ' + row.id);
  }
  requireThat(versions.length === 6 && versions.filter(r => r.oracle.outcome === 'refused').length === 3, 'version baseline accounting');
  requireThat(versions.every(r => !r.candidate.errors.length) && versions.filter(r => r.candidateDifferences.length).length === 3, 'version grammar acceptance is not baseline support');
  console.log(json(versions.map(r => ({id: r.id, baseline: r.oracle.outcome, scanner: r.scanner.analysis.refusals.length ? 'refused' : 'recognized', candidate: r.candidate.errors.length ? 'refused' : 'recognized'}))));
  console.log('PASS syntax milestones: if/for 17.0, let 18.1, template literals 19.2, exponent/in 20.0; baseline remains 18.2.10');
}

function checkRecovery(root, repo) {
  const cases = read(root + '/corpus/recovery.json');
  requireThat(Array.isArray(cases) && cases.length === 12 && new Set(cases.map(c => c.id)).size === cases.length, 'recovery corpus completion');
  const temporary = mkdtempSync(join(tmpdir(), 'angular-recovery-'));
  const input = join(temporary, 'cases.json'), output = join(temporary, 'trace.json');
  writeFileSync(input, json(cases));
  execFileSync('cargo', ['test', '--offline', '--locked', '--lib', 'ngtemplate::oracle_tests::angular_scope_current_trace', '--', '--ignored', '--exact'], {
    cwd: repo, stdio: 'inherit', env: {...process.env, ANGULAR_SCOPE_INPUT: input, ANGULAR_SCOPE_OUTPUT: output},
  });
  const trace = read(output);
  requireThat(same(trace.map(r => r.id), cases.map(c => c.id)), 'recovery trace completion');
  const rows = cases.map((c, i) => {
    const expected = oracle(c, root, {originalCoordinates: true}), row = trace[i];
    const refused = c.id.startsWith('recovery-prefix-') || ['recovery-let', 'recovery-if', 'recovery-for'].includes(c.id);
    const end = refused ? Buffer.byteLength(c.template) : Buffer.from(c.template).indexOf('}}') + 2;
    const reason = refused ? 'unclosed-or-ambiguous-interpolation' : 'interpolation-boundary';
    const ledger = [{id: c.id, reason, start: 0, end, templateSha256: hash(c.template), productionDiagnostic: 'unparsed-expression'}];
    requireThat((refused || !expected.diagnostics.length) && row.analysis.refusals.length === 1 && row.analysis.scan.gaps?.length === 1, 'recovery bounded refusal: ' + c.id);
    const result = compare(c, expected, row.analysis, ledger);
    requireThat(!result.differences.length, 'recovery target identity: ' + c.id + ' ' + json(result.differences));
    const origin = inlineOrigin(c.template);
    requireThat(row.inline.source === origin.source && same(row.inline.analysis, mappedAnalysis(row.analysis, origin)), 'recovery original inline spans: ' + c.id);
    return {id: c.id, templateSha256: hash(c.template), expected, scanner: row, result};
  });
  writeFileSync(repo + '/out/angular-boundaries/recovery.json', json({compiler, options, corpusDigest: hash(readFileSync(root + '/corpus/recovery.json')), rows}));
  console.log(`PASS recovery ${rows.length} supplemental templates: intervening declarations, comments and raw text retain compiler targets; ambiguous block runs refuse`);
}
