use super::scan_template;

fn reads(text: &str) -> Vec<(String, usize)> {
    let scan = scan_template(text, 10);
    assert!(scan.gaps.is_empty(), "{text}: {:?}", scan.gaps);
    scan.reads.into_iter().map(|r| (r.name, r.line)).collect()
}

fn names(text: &str) -> Vec<String> {
    reads(text).into_iter().map(|(name, _)| name).collect()
}

#[test]
fn angular_expression_scope_ac_1_microsyntax_uses_parent_on_each_line() {
    assert_eq!(
        names("<div *ngIf=\"title as title\">{{title}}</div>{{title}}"),
        ["title", "title"]
    );
    assert_eq!(
        reads("<li *ngFor=\"let item of item.children;\ntrackBy: item.id\">{{item}}</li>"),
        [("item".into(), 10), ("item".into(), 11)]
    );
    assert_eq!(names("<li *ngFor=\"let item = $implicit; of: items; index as i; let n = count\">{{item}}{{i}}{{n}}</li>"), ["items"]);
}

#[test]
fn angular_expression_scope_ac_1_declarations_keep_parser_coordinates() {
    for text in [
        "<div *ngIf=\"title as x; else: other as xx\">{{x}}{{xx}}</div>",
        "<li *ngFor=\"let\titem = $implicit; of: items; index as i\">{{item}}{{i}}</li>",
    ] {
        let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
        for row in analysis["occurrences"].as_array().unwrap() {
            let expected = match row["name"].as_str().unwrap() {
                "x" => Some((text.find("ngIf").unwrap(), text.find("else:").unwrap())),
                "xx" => Some((text.find("else:").unwrap(), text.find("\">{{").unwrap())),
                "item" => Some((text.find("let\t").unwrap(), text.find("of:").unwrap())),
                "i" => Some((text.find("index as").unwrap(), text.find("\">{{").unwrap())),
                _ => None,
            };
            if let Some((start, end)) = expected {
                assert_eq!(row["target"]["kind"], "Variable");
                assert_eq!(row["target"]["span"]["start"], start, "{text}");
                assert_eq!(row["target"]["span"]["end"], end, "{text}");
            }
        }
    }
}

#[test]
fn angular_expression_scope_ac_2_template_hosts_precede_body_locals() {
    for attrs in [
        "let-title [ngIf]=\"title\" (click)=\"save(title, $event)\"",
        "[ngIf]=\"title\" (click)=\"save(title, $event)\" let-title",
        "(click)=\"save(title, $event)\" let-title=\"value\" [ngIf]=\"title\"",
    ] {
        let text = format!("<ng-template {attrs}>{{{{title}}}}</ng-template>{{{{title}}}}");
        let mut actual = names(&text);
        actual.sort();
        assert_eq!(actual, ["save", "title", "title", "title"]);
    }
    assert_eq!(names("<ng-template let-title [title]=\"$event\" (click)=\"save(title, $event)\">{{title}}{{$event}}</ng-template>"), ["$event", "save", "title", "$event"]);
}

#[test]
fn angular_expression_scope_ac_3_shorthand_and_enclosing_declarations() {
    assert_eq!(names("<li *ngFor=\"let item of items\" [title]=\"item\" (click)=\"save(item, $event)\">{{item}}</li>{{item}}"), ["items", "save", "item"]);
    assert!(names("<b #title></b><div *ngIf=\"title as title\">{{title}}</div><ng-template let-title [title]=\"title\">{{title}}</ng-template>{{title}}").is_empty());
    assert_eq!(names("@let item = source; <li *ngFor=\"let item of item.children; trackBy: item.id\">{{item}}</li>{{item}}"), ["source"]);
    assert_eq!(names("<div *ngIf=\"title as title\"><div *ngIf=\"title as title\">{{title}}</div>{{title}}</div>{{title}}"), ["title", "title"]);
    assert_eq!(names("<ng-template let-title [title]=\"title\"><ng-template let-title [title]=\"title\">{{title}}</ng-template>{{title}}</ng-template>{{title}}"), ["title", "title"]);
}

#[test]
fn angular_expression_scope_ac_3_event_and_keyed_this_keep_common_policy() {
    assert_eq!(names("<div *ngIf=\"title as title\" (click)=\"save(title, $event)\" [title]=\"this['title']\">{{title}}</div>{{$event}}"), ["title", "save", "title", "$event"]);
}
