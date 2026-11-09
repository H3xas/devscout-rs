import { Component } from '@angular/core';

@Component({
  selector: 'app-numeric-forms',
  templateUrl: './numeric-forms.component.html',
})
export class NumericForms {
  count = 0;
  cond = false;
  title = '';
  foo = '';

  save(): void {}
}

@Component({
  selector: 'app-numeric-inline',
  template: `
    <div [title]="1.2.3 + count"></div>
    <div [title]="1e5e3 + count"></div>
    <div [title]="5. + count"></div>
    <div [title]=".5 + count"></div>
    <div [title]="1_000 + count"></div>
    <div [title]="1e-3 + count"></div>
    <div [title]="1E+3 + count"></div>
    <button (click)="save(1.2.3 + count)"></button>
    <p *ngIf="1.2.3 + count"></p>
    <div [title]="count + 1_"></div>
    <div [title]="count + 1__0"></div>
    <div [title]="count + 1e"></div>
    <div [title]="count + 1e+"></div>
    <div [title]="count + 1ex"></div>
    <div [title]="count + 1_.5"></div>
    <div [title]="count + 1._5"></div>
    <button (click)="count = 1_"></button>
    <button (click)="count = 1e"></button>
    <p *ngIf="count + 1_"></p>
    <p *ngIf="count + 1e"></p>
    <div [title]="123title"></div>
    <button (click)="count = 123title"></button>
    <div [title]="0xFF"></div>
    <div [title]="10n"></div>
    <div [title]="1.foo"></div>
    <p *ngIf="1title cond"></p>
    <div [title]="{1: count}"></div>
    <div [title]="{'k': count}"></div>
    <div [title]='{"k": count}'></div>
    <div [title]="{k: count}"></div>
    <div [title]="count"></div>
  `,
})
export class NumericInline {
  count = 0;
  cond = false;
  title = '';
  foo = '';

  save(): void {}
}
