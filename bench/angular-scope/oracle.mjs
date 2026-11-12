import * as ng from '@angular/compiler';
import ts from 'typescript';
import {readFileSync} from 'node:fs';
import {attributeOrigins} from './compiler-origins.mjs';
import {compiler, options, requireThat} from './schema.mjs';

requireThat(ng.VERSION.full === compiler, `compiler version ${ng.VERSION.full}`);
function matcher(caseRecord, root) {
  if (caseRecord.origin.selectors !== 'upstream-matcher') return new ng.SelectorMatcher();
  const source = readFileSync(root + '/corpus/sources/binding_spec.ts', 'utf8');
  const start = source.indexOf('class IdentityInputMapping');
  const end = source.indexOf("describe('findMatchingDirectivesAndPipes'");
  requireThat(start >= 0 && end > start, 'upstream metadata helper missing');
  const js = ts.transpile(source.slice(start, end), {target: ts.ScriptTarget.ES2022});
  return new Function('SelectorMatcher', 'CssSelector', js + '\nreturn makeSelectorMatcher();')(ng.SelectorMatcher, ng.CssSelector);
}
export function oracle(caseRecord, root, {originalCoordinates = false} = {}) {
  const parsed = ng.parseTemplate(caseRecord.template, caseRecord.id + '.html', options);
  const diagnostics = (parsed.errors ?? []).map(e => ({message: e.msg, start: e.span.start.offset, end: e.span.end.offset}));
  if (diagnostics.length) return {id: caseRecord.id, diagnostics, occurrences: [], interpolations: []};
  const bound = new ng.R3TargetBinder(matcher(caseRecord, root)).bind({template: parsed.nodes});
  const occurrences = [];
  const interpolations = [];
  const seen = new Set();
  const origins = originalCoordinates ? attributeOrigins(caseRecord.template) : [];
  function visit(value, event = false, map = at => at) {
    if (!value || typeof value !== 'object' || seen.has(value)) return;
    seen.add(value);
    if (Array.isArray(value)) { for (const v of value) visit(v, event, map); return; }
    const kind = value.constructor.name;
    if (kind === 'ASTWithSource') {
      const origin = origins.find(o => value.sourceSpan.start >= o.start && value.sourceSpan.end <= o.end);
      if (origin) map = origin.offset;
    }
    if (kind.replace(/\$\d+$/, '') === 'Interpolation') {
      for (const expression of value.expressions) {
        interpolations.push({start: map(expression.sourceSpan.start), end: map(expression.sourceSpan.end)});
      }
    }
    if (['PropertyRead', 'SafePropertyRead', 'PropertyWrite'].includes(kind)) {
      const receiver = value.receiver.constructor.name;
      const target = bound.getExpressionTarget(value);
      const start = map(value.nameSpan.start);
      const end = map(value.nameSpan.end);
      occurrences.push({
        occurrenceId: `${event ? 'event' : 'binding'}:${start}:${end}:${kind}`, kind, receiver, name: value.name,
        start, end,
        line: caseRecord.template.slice(0, start).split('\n').length,
        target: target ? {kind: target.constructor.name, name: target.name, start: target.sourceSpan.start.offset, end: target.sourceSpan.end.offset} : null,
        classification: target ? 'entity' : receiver === 'ImplicitReceiver' || receiver === 'ThisReceiver'
          ? (event && value.name === '$event' ? 'event' : 'component') : 'nested',
        referenceTarget: target?.constructor.name === 'Reference' ? (bound.getReferenceTarget(target)?.directive?.name ?? null) : null,
      });
    }
    for (const [key, child] of Object.entries(value)) {
      if (['sourceSpan', 'nameSpan', 'keySpan', 'valueSpan', 'handlerSpan', 'span', 'i18n', 'startSourceSpan', 'endSourceSpan'].includes(key)) continue;
      if (typeof child === 'object') visit(child, event || kind === 'BoundEvent', map);
    }
  }
  visit(parsed.nodes);
  occurrences.sort((a, b) => a.start - b.start || a.occurrenceId.localeCompare(b.occurrenceId));
  interpolations.sort((a, b) => a.start - b.start || a.end - b.end);
  return {id: caseRecord.id, diagnostics, occurrences, interpolations};
}
