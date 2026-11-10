import { Component } from '@angular/core';

@Component({
  selector: 'app-valueless-keys',
  templateUrl: './valueless-keys.component.html',
})
export class ValuelessKeys {
  cond = '';
  extra = '';
  source = '';
  xs = [];
  trackBy = '';
  let = '';
  index = '';
  a = '';
  i = '';
  value = '';
  title = '';
  xFF = '';
  n = '';
  foo = '';
}

@Component({
  selector: 'app-valueless-inline',
  template: `
<p *ngIf="cond; extra"></p>
<p *ngIf="cond; extra:"></p>
<p *ngIf="cond; extra as value">{{ value }}</p>
<p *ngIf="cond; extra: as value">{{ value }}</p>
<p *ngFor="let a of xs; trackBy let i = index">{{ a }}{{ i }}</p>
<p *ngFor="let a of xs; trackBy: let i = index">{{ a }}{{ i }}</p>
<p *ngIf="123title"></p>
<p *ngIf="0xFF"></p>
<p *ngIf="10n"></p>
<p *ngIf="1.foo"></p>
<p *ngIf="1title cond"></p>
<p *ngIf="extra"></p>
<p *ngIf="cond; extra: source"></p>
<p>{{ a }}{{ i }}{{ value }}</p>
<p *ngIf="cond; extra as"></p>
<p *ngIf="cond; extra: as"></p>
<p *ngIf="cond; extra let"></p>
<p *ngIf="cond; extra: source +"></p>
<p *ngIf="cond; extra;"></p>
<p *ngIf="cond; extra,"></p>
<p [title]="123title"></p>
<p (click)="cond = 123title"></p>
<p [title]="0xFF"></p>
<p (click)="cond = 0xFF"></p>
<p [title]="10n"></p>
<p (click)="cond = 10n"></p>
<p [title]="1.foo"></p>
<p (click)="cond = 1.foo"></p>
`,
})
export class ValuelessInline {
  cond = '';
  extra = '';
  source = '';
  xs = [];
  trackBy = '';
  let = '';
  index = '';
  a = '';
  i = '';
  value = '';
  title = '';
  xFF = '';
  n = '';
  foo = '';
}
