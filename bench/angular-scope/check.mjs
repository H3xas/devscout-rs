import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {pathToFileURL} from 'node:url';
import {base, compiler, hash, loadCorpus, options, read, requireThat, unique} from './schema.mjs';
import {checkCurrent} from './current.mjs';
import {checkDocs, checkCI} from './gates.mjs';

const root = fileURLToPath(new URL('.', import.meta.url)).replace(/\/$/, '');
export function checkBaseline() {
  const {cases, digest} = loadCorpus(root);
  const report = read(root + '/baseline/report.json');
  requireThat(report.schemaVersion === 1 && report.base === base, 'baseline base/version');
  requireThat(report.compiler === compiler && JSON.stringify(report.options) === JSON.stringify(options), 'baseline compiler/options');
  requireThat(report.manifestDigest === digest, 'baseline manifest digest');
  for (const artifact of report.artifacts) {
    requireThat(hash(readFileSync(root + '/baseline/' + artifact.path)) === artifact.sha256, `baseline artifact ${artifact.path}`);
  }
  requireThat(report.artifacts.length === 2, 'baseline artifacts missing');
  const oracle = read(root + '/baseline/oracle.json');
  const product = read(root + '/baseline/product.json');
  for (const rows of [oracle, product, report.differences]) {
    unique(rows, 'id');
    requireThat(JSON.stringify(rows.map(r => r.id)) === JSON.stringify(cases.map(c => c.id)), 'baseline case set');
  }
  let properties = 0, failures = 0, refusals = 0;
  for (let i = 0; i < cases.length; i++) {
    unique(oracle[i].occurrences, 'occurrenceId');
    requireThat(product[i].identity === 'unrepresented' && report.differences[i].identity === 'unrepresented', 'original identity accounting');
    properties += oracle[i].occurrences.length;
    failures += oracle[i].diagnostics.length;
    refusals += product[i].scan.gaps?.length ?? 0;
  }
  requireThat(properties > 0 && report.totals.templates === cases.length && report.totals.propertyOccurrences === properties && report.totals.unrepresented === properties && report.totals.parserFailures === failures && report.totals.devscoutRefusals === refusals, 'baseline totals');
  requireThat(report.productionSourceIdentity && report.tree && report.versions.node && report.versions.rustc, 'baseline provenance');
  console.log(`PASS baseline ${cases.length} templates, ${properties} property occurrences (original identity unrepresented), ${failures} parser diagnostics, ${refusals} scanner refusals; manifest ${digest}`);
  return report;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const flag = process.argv[2];
    requireThat(['--check-baseline', '--check', '--check-ci', '--check-docs', '--check-mutations', '--check-boundaries', '--check-parser-selection', '--check-versions'].includes(flag), 'unknown check');
    const repo = fileURLToPath(new URL('../..', import.meta.url));
    if (['--check-boundaries', '--check-parser-selection', '--check-versions'].includes(flag)) {
      const delivery = await import('./boundary-delivery.mjs');
      if (flag === '--check-boundaries') delivery.checkBoundaries(root);
      else if (flag === '--check-versions') delivery.checkVersions(root);
      else delivery.checkParserSelection(root);
    }
    else if (flag === '--check-docs') checkDocs(repo);
    else if (flag === '--check-ci') {
      checkCI(repo);
      checkBaseline();
      checkCurrent(root);
    }
    else if (flag === '--check-mutations') {
      const {checkMutations} = await import('./mutations.mjs');
      checkMutations(root, process.argv[3]);
    } else {
      checkBaseline();
      if (flag === '--check') checkCurrent(root);
    }
  } catch (error) {
    console.error('FAIL ' + error.message);
    process.exitCode = 1;
  }
}
