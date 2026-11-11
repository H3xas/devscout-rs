import {Component} from '@angular/core';
@Component({template: `<div *ngIf="title as title">{{title}}</div>
<li *ngFor="let item of item.children;
 trackBy: item.id" [title]="item">{{item}}</li>
<ng-template let-title [ngIf]="title"
 (click)="save(title, $event)" [title]="$event">{{title}}</ng-template>
<span #ref></span><b *ngIf="ref as ref">{{ref}}</b>
<ng-template let-title [title]="title">{{title}}</ng-template>
<li *ngFor="let hidden of items" [title]="hidden">{{hidden}}</li>
<div *ngIf="title as title"><div *ngIf="title as title">{{title}}</div>{{title}}</div>
{{title}} {{item}}`})
export class InlinePresent { title = null; item = null; items = []; $event = null; save(...args: any[]) {} hidden = null; ref = null; }
@Component({template: `<div *ngIf="title as title">{{title}}</div>
<li *ngFor="let item of item.children;
 trackBy: item.id" [title]="item">{{item}}</li>
<ng-template let-title [ngIf]="title"
 (click)="save(title, $event)" [title]="$event">{{title}}</ng-template>
<span #ref></span><b *ngIf="ref as ref">{{ref}}</b>
<ng-template let-title [title]="title">{{title}}</ng-template>
<li *ngFor="let hidden of items" [title]="hidden">{{hidden}}</li>
<div *ngIf="title as title"><div *ngIf="title as title">{{title}}</div>{{title}}</div>
{{title}} {{item}}`})
export class InlineAbsent { title = null; item = null; items = []; $event = null; save(...args: any[]) {} }
