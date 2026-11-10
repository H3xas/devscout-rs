import {Component} from '@angular/core';
@Component({templateUrl: './view.html'})
export class ScopedView { source = null; ready = null; items = null; item = null; i = null; user = null; later = null; caption = null; ref = null; child = null; }
@Component({templateUrl: './view.html'})
export class SharedView { source = null; ready = null; items = null; item = null; i = null; user = null; later = null; caption = null; ref = null; child = null; }
@Component({template: `
{{later}}
@let later = source;
@if (ready; as user) {
  @for (item of items; track item; let i = $index) {
    <div>{{item.name}} {{i}} {{user}} {{later}} {{caption}}</div>
  } @empty { {{item}} }
} @else { {{user}} }
<ng-template #ref>{{child}}<span #child></span></ng-template>
{{ref}} {{child}} {{missing}}
`})
export class InlineView { source = null; ready = null; items = null; item = null; i = null; user = null; later = null; caption = null; ref = null; child = null; }
