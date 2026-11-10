import ts from 'typescript';
import {readFileSync, writeFileSync, readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {hash, json, compiler, version, options} from './schema.mjs';
import {generate, recipe} from './generate.mjs';

const root = fileURLToPath(new URL('.', import.meta.url));
const original = name => readFileSync(root + 'corpus/sources/' + name, 'utf8');
const forms = text => [
  ...(/@for\b/.test(text) ? ['for'] : []), ...(/@if\b/.test(text) ? ['if'] : []),
  ...(/@let\b/.test(text) ? ['let'] : []), ...(/#|ref-/.test(text) ? ['ref'] : []),
  ...(/@switch|@defer|ng-template|ng-content/.test(text) ? ['containers'] : []),
  ...(/\*\w|let-/.test(text) ? ['structural'] : []),
];
const cases = [];
const nonliteral = [];
function extract(name, source) {
  const text = original(name);
  const ast = ts.createSourceFile(name, text, ts.ScriptTarget.Latest, true);
  function visit(node, testName = '', selectors = null) {
    if (ts.isCallExpression(node) && node.expression.getText(ast) === 'it') {
      testName = node.arguments[0]?.text ?? '';
      selectors = node.getText(ast).includes('makeSelectorMatcher()') ? 'upstream-matcher' : null;
    }
    let literal;
    if (source === 'upstream') {
      if (ts.isCallExpression(node) && node.expression.getText(ast) === 'parseTemplate') literal = node.arguments[0];
      if (ts.isVariableDeclaration(node) && node.name.getText(ast) === 'template' && node.initializer && ts.isNoSubstitutionTemplateLiteral(node.initializer)) literal = node.initializer;
    } else if (ts.isPropertyAssignment(node) && node.name.getText(ast) === 'template') literal = node.initializer;
    if (literal) {
      const location = ast.getLineAndCharacterOfPosition(literal.getStart(ast));
      if (ts.isStringLiteralLike(literal)) {
        cases.push({id: `${source}-${location.line + 1}`, template: literal.text, forms: forms(literal.text), source, group: 'scope', origin: {path: name, line: location.line + 1, offset: literal.getStart(ast), testName, selectors, transform: 'typescript-literal-value-v1'}});
      } else nonliteral.push({path: name, line: location.line + 1, expression: literal.getText(ast), disposition: 'not-literal'});
    }
    ts.forEachChild(node, child => visit(child, testName, selectors));
  }
  visit(ast);
}
extract('binding_spec.ts', 'upstream');
extract('zorro-select.ts', 'zorro');
const material = original('material-select.html');
cases.push({id: 'material-select', template: material, forms: forms(material), source: 'material', group: 'scope', origin: {path: 'material-select.html', line: 1, transform: 'identity'}});
cases.push(...generate());
cases.push(...JSON.parse(original('boundaries.json')).map(c => ({id: 'boundary-' + c.id, template: c.source, forms: [...forms(c.source), 'boundaries'], source: 'boundaries', group: c.group, origin: {path: 'boundaries.json', case: c.id, transform: 'identity'}})));
const bytes = json(cases);
const revisions = {angular: '48eac2320d66bca2b07d29f65b15636f4abadb50', material: '809f927ad2837c71c62fea7c83dd4632a38c5f7f', zorro: '23eab984ce098ee995818fe9d78a58a3d4a7a5d1'};
const sources = ['sources', 'LICENSES'].flatMap(dir => readdirSync(root + 'corpus/' + dir).sort().map(name => ({path: dir + '/' + name, sha256: hash(readFileSync(root + 'corpus/' + dir + '/' + name))})));
const manifest = {schemaVersion: version, revision: 1, compiler, options, compilerIntegrity: 'sha512-cu+Uq1nnyl00Glg0+2uvm+Xpaq5b4YvWpaLGGtit7uGETAJ4L/frlBVeaTRhEoaIAGBI+RRlyuFLae+etQDA0w==', revisions, sources, generator: recipe, nonliteral, caseCount: cases.length, casesSha256: hash(bytes)};
writeFileSync(root + 'corpus/cases.json', bytes);
writeFileSync(root + 'corpus/manifest.json', json(manifest));
console.log(json({caseCount: cases.length, nonliteral, manifestSha256: hash(json(manifest))}));
