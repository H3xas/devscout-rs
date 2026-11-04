import { Component } from '@angular/core';

@Component({
  selector: 'app-entity-forms',
  templateUrl: './entity-forms.component.html',
})
export class EntityForms {
  entityFirst = '';
  entityReady = false;
  entityCaption = '';
  entityDraft = '';
  entityLimit = 0;
  entityResult = '';

  entityPick(value: boolean): void {}
}

@Component({
  selector: 'app-entity-single',
  template: '<p [title]="entityFirst &amp;&amp; entityReady">{{ entityCaption }}</p>',
})
export class EntitySingle {
  entityFirst = '';
  entityReady = false;
  entityCaption = '';
}

@Component({
  selector: 'app-entity-double',
  template: "<p [title]=\"entityFirst &#38;&#38; entityReady\">{{ entityCaption }}</p>",
})
export class EntityDouble {
  entityFirst = '';
  entityReady = false;
  entityCaption = '';
}

@Component({
  selector: 'app-entity-backtick',
  template: `
    <p [title]="entityFirst &lt;= entityLimit">{{ entityCaption }}</p>
    <p>{{ entityResult &#10; &amp;&amp; entityLimit }}</p>
  `,
})
export class EntityBacktick {
  entityFirst = '';
  entityLimit = 0;
  entityCaption = '';
  entityResult = '';
}

@Component({
  selector: 'app-entity-conjunction',
  template: '<p [title]="entityCaption&&entityLimit">{{ entityFirst &&entityReady }}</p>',
})
export class EntityConjunction {
  entityCaption = '';
  entityLimit = 0;
  entityFirst = '';
  entityReady = false;
}
