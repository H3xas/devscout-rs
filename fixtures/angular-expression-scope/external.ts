import {Component} from '@angular/core';
@Component({templateUrl: './view.html'})
export class ExternalPresent { title = null; item = null; items = []; $event = null; save(...args: any[]) {} hidden = null; ref = null; }
@Component({templateUrl: './view.html'})
export class ExternalAbsent { title = null; item = null; items = []; $event = null; save(...args: any[]) {} }
