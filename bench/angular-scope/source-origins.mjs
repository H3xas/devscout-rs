import ts from 'typescript';
import {readFileSync} from 'node:fs';
import {byteOffset} from './boundaries.mjs';
import {hash, requireThat} from './schema.mjs';

export function originalLiteral(c, root) {
  if (c.origin.transform !== 'typescript-literal-value-v1') return null;
  const source = readFileSync(root + '/corpus/sources/' + c.origin.path, 'utf8');
  const ast = ts.createSourceFile(c.origin.path, source, ts.ScriptTarget.Latest, true);
  let literal;
  function visit(node) {
    if (ts.isStringLiteralLike(node) && node.getStart(ast) === c.origin.offset) literal = node;
    ts.forEachChild(node, visit);
  }
  visit(ast);
  requireThat(literal?.text === c.template, 'original literal identity: ' + c.id);
  const start = literal.getStart(ast) + 1;
  return {raw: source.slice(start, literal.end - 1), start: byteOffset(source, start), firstLine: c.origin.line, path: c.origin.path, sourceSha256: hash(source)};
}

export function literalMap(original, template) {
  const offsets = [], lines = [original.firstLine];
  let cooked = '', rawOffset = 0, line = original.firstLine;
  const pattern = /\\[nrt\\'"`$/]|\r\n|[\s\S]/gu;
  for (const match of original.raw.matchAll(pattern)) {
    const raw = match[0];
    const value = (raw === '\r\n' || raw === '\r') ? '\n' : raw[0] === '\\' ? ({n: '\n', r: '\r', t: '\t'}[raw[1]] ?? raw[1]) : raw;
    for (let i = 0; i < Buffer.byteLength(value); i++) offsets.push(original.start + rawOffset + i);
    cooked += value;
    rawOffset += Buffer.byteLength(raw);
    line += raw.split('\n').length - 1;
    if (value === '\n') lines.push(line);
  }
  offsets.push(original.start + Buffer.byteLength(original.raw));
  requireThat(cooked === template, 'original literal decoding');
  return {offset: at => {
    requireThat(Number.isInteger(at) && at >= 0 && at < offsets.length, 'original source offset');
    return offsets[at];
  }, line: at => lines[at - 1]};
}
