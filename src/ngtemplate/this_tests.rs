use super::*;

fn reads(text: &str) -> Vec<(String, usize)> {
    scan_template(text, 1)
        .reads
        .into_iter()
        .map(|r| (r.name, r.line))
        .collect()
}

fn names(text: &str) -> Vec<String> {
    reads(text).into_iter().map(|(n, _)| n).collect()
}

fn gaps(text: &str) -> Vec<(usize, GapReason)> {
    scan_template(text, 1)
        .gaps
        .into_iter()
        .map(|g| (g.line, g.reason))
        .collect()
}

fn one_gap(text: &str) {
    assert_eq!(gaps(text), [(1, GapReason::UnparsedExpression)], "{text}");
    assert_eq!(names(text), Vec::<String>::new(), "{text}");
}

fn no_gap(text: &str) {
    assert_eq!(gaps(text), [], "{text}");
}

const KEYED_ROOTS: &[&str] = &[
    "this['title']",
    "this[\"title\"]",
    "this?.['title']",
    "this!['title']",
    "(this)['title']",
    "((this!))['title']",
];

#[test]
fn angular_this_keyed_ac_1_each_root_and_quote_reads_the_member() {
    for form in KEYED_ROOTS {
        let text = format!("<p>{{{{ {form} }}}}</p>");
        assert_eq!(names(&text), ["title"], "{form}");
        no_gap(&text);
    }
    for form in ["this!.title", "(this).title"] {
        let text = format!("<p>{{{{ {form} }}}}</p>");
        assert_eq!(names(&text), ["title"], "{form}");
        no_gap(&text);
    }
    let quoted = "{{ this['my-prop'] }}";
    assert_eq!(names(quoted), ["my-prop"]);
    no_gap(quoted);
    let unicode = "{{ this['żółw'] }}";
    assert_eq!(names(unicode), ["żółw"]);
    no_gap(unicode);
}

#[test]
fn angular_this_keyed_ac_1_each_binding_kind_gives_the_same_reads() {
    for text in [
        "<a [title]=\"this['title']\"></a>",
        "<a [(title)]=\"this['title']\"></a>",
        "<p>{{ this['title'] }}</p>",
        "<a alt=\"{{ this['title'] }}\"></a>",
        "<button (click)=\"this['title']\"></button>",
    ] {
        assert_eq!(names(text), ["title"], "{text}");
        no_gap(text);
    }
    let action = "<button (click)=\"this['title'] = $event\"></button>";
    assert_eq!(names(action), ["title"]);
    no_gap(action);
}

#[test]
fn angular_this_keyed_ac_1_microsyntax_values_read_the_key() {
    let ng_if = "<p *ngIf=\"this['ready']\"></p>";
    assert_eq!(names(ng_if), ["ready"]);
    no_gap(ng_if);
    let ng_for = "<li *ngFor=\"let x of this['items']; trackBy: this['track']\"></li>";
    assert_eq!(names(ng_for), ["items", "track"]);
    no_gap(ng_for);
}

#[test]
fn angular_this_keyed_ac_1_the_read_has_the_key_line() {
    let text = "<a\n  [title]=\"this['first'] +\n    this['second']\"></a>";
    assert_eq!(
        reads(text),
        [("first".to_string(), 2), ("second".to_string(), 3)]
    );
    let shifted = scan_template("<a [title]=\"this['title']\"></a>", 10);
    assert_eq!(
        shifted
            .reads
            .into_iter()
            .map(|r| (r.name, r.line))
            .collect::<Vec<_>>(),
        [("title".to_string(), 10)]
    );
}

#[test]
fn angular_this_keyed_ac_1_later_steps_and_other_forms_keep_their_reads() {
    let chain = "{{ this['user'].name }}";
    assert_eq!(names(chain), ["user"]);
    no_gap(chain);
    let call = "<button (click)=\"this['save'](item)\"></button>";
    assert_eq!(names(call), ["save", "item"]);
    no_gap(call);
    for (text, expected) in [
        ("{{ this.title }}", ["title"]),
        ("{{ this?.title }}", ["title"]),
        ("{{ user['name'] }}", ["user"]),
    ] {
        assert_eq!(names(text), expected, "{text}");
        no_gap(text);
    }
}

#[test]
fn angular_this_keyed_ac_1_a_deep_root_reads_the_key() {
    let deep = format!(
        "<p>{{{{ {}{}{}['title'] }}}}</p>",
        "(".repeat(5000),
        "this",
        ")".repeat(5000)
    );
    assert_eq!(names(&deep), ["title"]);
    no_gap(&deep);
}

#[test]
fn angular_this_keyed_ac_2_no_local_hides_a_keyed_read() {
    let let_local = "<ng-template let-title>{{ this['title'] }}</ng-template>";
    assert_eq!(names(let_local), ["title"]);
    no_gap(let_local);
    let structural = "<li *ngFor=\"let title of items\">{{ this['title'] }}</li>";
    assert_eq!(names(structural), ["items", "title"]);
    no_gap(structural);
    let reference = "<input #title>{{ this['title'] }}";
    assert_eq!(names(reference), ["title"]);
    no_gap(reference);
}

#[test]
fn angular_this_keyed_ac_2_a_local_still_hides_a_dotted_read() {
    let let_local = "<ng-template let-title>{{ this.title }}</ng-template>";
    assert_eq!(names(let_local), Vec::<String>::new());
    no_gap(let_local);
    let structural = "<li *ngFor=\"let title of items\">{{ this.title }}</li>";
    assert_eq!(names(structural), ["items"]);
    no_gap(structural);
    let reference = "<input #title>{{ this.title }}";
    assert_eq!(names(reference), Vec::<String>::new());
    no_gap(reference);
}

#[test]
fn angular_this_keyed_ac_3_each_refused_key_gives_one_row() {
    for form in [
        "this[key]",
        "this['ti' + 'tle']",
        "this[0]",
        "this[('title')]",
        "this['ti\\'tle']",
        "this['']",
        "this['#x']",
        "this['true']",
    ] {
        one_gap(&format!("<p>{{{{ {form} }}}}</p>"));
    }
}

#[test]
fn angular_this_keyed_ac_3_each_refused_step_gives_one_row() {
    for form in ["this.$any", "this()", "this?.()"] {
        one_gap(&format!("<p>{{{{ {form} }}}}</p>"));
    }
}

#[test]
fn angular_this_keyed_ac_3_each_wrapper_gives_one_row() {
    for form in [
        "$any(this)['title']",
        "(c ? this : x)['title']",
        "(this ?? x)['title']",
    ] {
        one_gap(&format!("<p>{{{{ {form} }}}}</p>"));
    }
}

#[test]
fn angular_this_keyed_ac_3_each_value_use_gives_one_row() {
    for text in [
        "{{ this | json }}",
        "<a [x]=\"handle(this)\"></a>",
        "{{ this }}",
        "{{ [this] }}",
        "{{ {a: this} }}",
        "{{ {this} }}",
        "{{ typeof this }}",
    ] {
        one_gap(text);
    }
}

#[test]
fn angular_this_keyed_ac_3_event_forms_give_one_row() {
    for form in ["this['$event']", "this.$event", "this = x"] {
        one_gap(&format!("<button (click)=\"{form}\"></button>"));
    }
}

#[test]
fn angular_this_keyed_ac_3_a_later_expression_still_reads() {
    let text = "{{ this[key] }}\n{{ name }}";
    assert_eq!(gaps(text), [(1, GapReason::UnparsedExpression)]);
    assert_eq!(reads(text), [("name".to_string(), 2)]);
}
