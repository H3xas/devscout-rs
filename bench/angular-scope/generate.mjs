export const recipe = {seed: 243, depth: 4, count: 24, grammarVersion: 1};
export function generate() {
  const cases = [
    ['loop-context', '@for (item of item; track item; let i = $index, n = $count) { {{item}} {{i}} {{n}} {{$first}} {{$last}} {{$even}} {{$odd}} } @empty { {{item}} {{i}} }', ['for']],
    ['conditional-siblings', '@if (user$ | async; as user) { {{user.name}} } @else if (other) { {{user}} } @else { {{user}} } {{user}}', ['if']],
    ['let-forward-self', '{{value}} {{this.value}} @let value = value + source; <div>{{value}}</div>{{value}}', ['let']],
    ['reference-forward', '{{ref}} <div #ref></div> {{this.ref}} {{this["ref"]}}', ['ref']],
    ['reference-template', '{{outer}} {{inner}} <ng-template #outer>{{inner}} <span ref-inner></span></ng-template>{{inner}}', ['ref', 'containers']],
    ['first-declaration', '{{x}} <div #x></div><span #x></span>', ['ref']],
    ['nearest-later', '@let x = source; @if (flag) { {{x}} @let x = inner; {{x}} } @else { {{x}} } {{x}}', ['let', 'if']],
    ['switch-siblings', '@switch (choice) { @case (first) { {{x}} @let x = source; } @default { {{x}} } } {{x}}', ['let', 'containers']],
    ['defer-siblings', '@defer (when ready) { {{x}} @let x = source; } @placeholder { {{x}} } @loading { {{x}} } @error { {{x}} } {{x}}', ['let', 'containers']],
    ['content-fallback', '<ng-content>{{x}} @let x = source;</ng-content>{{x}}', ['let', 'containers']],
    ['ordinary-elements', '<div>@let x = source;<span>{{x}}</span></div>{{x}}', ['let']],
    ['event-local', '<button (click)="save($event)">{{ $event }}</button>', ['ref']],
    ['no-track', '@for (item of items) { {{item}} }', ['for']],
    ['crossing', '<div>@for (a of b; track a) {<span></div>}', ['for']],
    ['else-alias', '@if (first) {} @else if (second; as alias) { {{alias}} }', ['if']],
    ['bad-alias', '@for (x of xs; track x; let i = missing) { {{i}} }', ['for']],
    ['duplicate-alias', '@for (x of xs; track x; let i = $index, i = $count) { {{i}} }', ['for']],
    ['structural-host', '<div *ngIf="user as local" [title]="local">{{local}}</div>{{local}}', ['structural']],
    ['structural-for', '<div *ngFor="let x of items; trackBy: track" [title]="x">{{x}}</div>', ['structural']],
    ['template-host', '<ng-template let-x [title]="x" (click)="save($event, x)">{{x}}</ng-template>', ['structural']],
    ['encoded-delimiters', '&#64;let x = source; &#123;{{x}}&#125;', ['let', 'boundaries']],
    ['literal-delimiters', '<!-- @let x = source; -->{{ "@for (x of xs) {" + title }}', ['boundaries']],
    ['unclosed-let', '@let x = source {{x}}', ['let']],
    ['unclosed-block', '@if (flag) { {{x}}', ['if']],
  ].map(([id, template, forms]) => ({id, template, forms, source: 'generated', group: 'scope', origin: {recipe}}));
  for (let i = 0; i < recipe.count; i++) {
    let template = '{{x}}';
    for (let depth = 0; depth <= i % recipe.depth; depth++) {
      template = (i + depth + recipe.seed) % 2
        ? `@for (x of items; track x; let ix = $index) { <b>${template} {{ix}}</b> } @empty { {{x}} }`
        : `@if (flag; as x) { <i>${template}</i> } @else { {{x}} }`;
    }
    cases.push({id: `nested-${i}`, template, forms: ['for', 'if'], source: 'generated', group: 'scope', origin: {recipe, index: i}});
  }
  return cases;
}
