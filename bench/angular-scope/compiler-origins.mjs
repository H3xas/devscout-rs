import * as ng from '@angular/compiler';
import {requireThat} from './schema.mjs';

export function attributeOrigins(template) {
  const maps = [];
  const cache = new Map();
  function decode(reference) {
    if (!cache.has(reference)) {
      const parsed = new ng.HtmlParser().parse(reference, 'entity');
      cache.set(reference, parsed.rootNodes.map(n => n.value ?? '').join(''));
    }
    return cache.get(reference);
  }
  function visit(node) {
    for (const attr of node.attrs ?? []) {
      if (!attr.valueSpan) continue;
      const start = attr.valueSpan.start.offset, end = attr.valueSpan.end.offset;
      const raw = template.slice(start, end), offsets = [];
      let decoded = '';
      for (let i = 0; i < raw.length;) {
        const entity = raw.slice(i).match(/^&(?:#[xX][a-fA-F0-9]+|#[0-9]+|[a-zA-Z][a-zA-Z0-9]*);/);
        const spelling = entity?.[0] ?? (raw.startsWith('\r\n', i) ? '\r\n' : String.fromCodePoint(raw.codePointAt(i)));
        const value = entity ? decode(spelling) : spelling === '\r\n' || spelling === '\r' ? '\n' : spelling;
        for (let j = 0; j < value.length; j++) offsets.push(start + i + (value === spelling ? j : 0));
        decoded += value;
        i += spelling.length;
      }
      offsets.push(end);
      requireThat(decoded === attr.value, 'compiler attribute origin decoding');
      maps.push({start, end: start + decoded.length, offset: at => {
        requireThat(Number.isInteger(at) && at >= start && at - start < offsets.length, 'compiler attribute origin offset');
        return offsets[at - start];
      }});
    }
    for (const child of node.children ?? []) visit(child);
  }
  new ng.HtmlParser().parse(template, 'origins').rootNodes.forEach(visit);
  return maps;
}
