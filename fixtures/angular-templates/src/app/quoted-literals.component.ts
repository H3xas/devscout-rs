import { Component } from '@angular/core';

@Component({ templateUrl: './quoted-literals.component.html' })
export class QuotedExternal {
  qTerm = '';
  qPage = 1;
  qCaption = '';
  qValue = '';
  qAfter = '';
  'a&b' = '';
  qSave(value: string, caption: string): void {}
}

@Component({ template: `
<a [href]="'/s?q=' + qTerm + '&page=' + qPage"></a>
<p [title]="'Tom&Jerry' + qCaption"></p>
<button (click)="qSave('a&b', qCaption)"></button>
<div *ngIf="qValue === 'a&b'"></div>
{{ 'a&b' + qCaption }}
<p title="{{ '&frac12;' + qCaption }}"></p>
{{ this['a&b'] }}
{{ this?.['a&amp;b'] }}
{{ this['missing&key'] }}
{{ this[qCaption] }}
{{ this['a&bsol;b'] }}
<p [title]="qCaption + '&nosuchentity;'"></p>
{{ '&nosuchentity;' + qCaption }}
{{ qAfter }}
` })
export class QuotedInline {
  qTerm = '';
  qPage = 1;
  qCaption = '';
  qValue = '';
  qAfter = '';
  'a&b' = '';
  qSave(value: string, caption: string): void {}
}

@Component({ template: '<p [x]="&apos;a&amp;b&apos; + qCaption" (click)="qSave(&apos;a&amp;b&apos;, qCaption)" *ngIf="qValue === &apos;a&amp;b&apos;" title="{{ &apos;a&amp;b&apos; + qCaption }}">{{ &apos;a&amp;b&apos; + qCaption }}</p>' })
export class QuotedSingle {
  qTerm = '';
  qPage = 1;
  qCaption = '';
  qValue = '';
  qAfter = '';
  'a&b' = '';
  qSave(value: string, caption: string): void {}
}

@Component({ template: "<p [x]='&quot;a&amp;b&quot; + qCaption' (click)='qSave(&quot;a&amp;b&quot;, qCaption)' *ngIf='qValue === &quot;a&amp;b&quot;' title='{{ &quot;a&amp;b&quot; + qCaption }}'>{{ &quot;a&amp;b&quot; + qCaption }}</p>" })
export class QuotedDouble {
  qTerm = '';
  qPage = 1;
  qCaption = '';
  qValue = '';
  qAfter = '';
  'a&b' = '';
  qSave(value: string, caption: string): void {}
}
