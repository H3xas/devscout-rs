@Component({templateUrl: "./view.html"})
export class External { title = ""; later = ""; local = ""; hidden = false; ready = true; a = 1; b = 2; }
@Component({template: "@let local = title;\nπ😀 {{ '}}' + title }}\n<p title=\"{{a<b}}\">{{ {key: title} }}</p>\n{{ '@if (hidden) {' }} @if (ready) { {{ local }} }\n{{ 'a }}\n{{ later }}\n"})
export class Inline { title = ""; later = ""; local = ""; hidden = false; ready = true; a = 1; b = 2; }
