import { Component } from '@angular/core';

@Component({
  selector: 'app-trailing-list',
  templateUrl: './trailing-list.component.html',
})
export class TrailingList {
  title = '';
  suffix = '';
}

@Component({
  selector: 'app-trailing-inline',
  template: '<div [title]="[title, suffix,]"></div>',
})
export class TrailingInline {
  title = '';
  suffix = '';
}
