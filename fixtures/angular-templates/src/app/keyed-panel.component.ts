import { Component } from '@angular/core';

@Component({
  selector: 'app-keyed-panel',
  templateUrl: './keyed-panel.component.html',
})
export class Panel {
  title = '';
  'my-prop' = '';
}

@Component({
  selector: 'app-inline-keyed-panel',
  template: `
    <div [title]="this['title']"></div>
    <div [title]="this?.['my-prop']"></div>
    <div [title]="this['missing']"></div>
    <div [title]="this[key]"></div>
    <div [title]="$any(this)['title']"></div>
  `,
})
export class InlinePanel {
  title = '';
  'my-prop' = '';
}
