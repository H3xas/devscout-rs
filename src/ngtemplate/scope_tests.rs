use super::{scan_template, GapReason};

fn names(text: &str) -> Vec<String> {
    let scan = scan_template(text, 1);
    assert!(scan.gaps.is_empty(), "{text}: {:?}", scan.gaps);
    scan.reads.into_iter().map(|r| r.name).collect()
}

#[test]
fn angular_scope_ac_2_loop_expression_views_and_context() {
    assert_eq!(names("@for (item of item; track item; let i = $index, n = $count) { {{item}} {{i}} {{n}} {{$first}} {{$last}} {{$even}} {{$odd}} } @empty { {{item}} {{i}} }"), ["item", "item", "i"]);
    assert_eq!(names("@let item = outer; @for (item of items; track item) { @for (item of item.children; track item) { {{item}} } } @empty { {{item}} } {{item}}"), ["outer", "items"]);
    assert_eq!(names("@for (x of xs; track x) { {{$index}} {{$count}} {{$first}} {{$last}} {{$even}} {{$odd}} {{this?.x}} }"), ["xs"]);
}

#[test]
fn angular_scope_ac_3_conditional_branch_isolation() {
    assert_eq!(names("@if (user; as user) { {{user}} }"), ["user"]);
    assert_eq!(names("@if (user$ | async; as user) { {{user.name}} @if (user; as user) { {{user}} } } @else if (other) { {{user}} } @else { {{user}} } {{user}}"), ["user$", "other", "user", "user", "user"]);
    let scan = scan_template(
        "@if (first) {} @else if (second; as alias) { {{alias}} }",
        1,
    );
    assert!(scan.reads.is_empty());
    assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
}

#[test]
fn angular_scope_ac_2_declaration_coordinates_distinguish_context_and_aliases() {
    let text = "@for (item of items; track item; let i = $index, n = $count) { {{item}} {{i}} {{n}} {{$index}} {{$count}} {{$first}} {{$last}} {{$even}} {{$odd}} }";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    let body = text.find('{').unwrap() + 1;
    for occurrence in analysis["occurrences"].as_array().unwrap() {
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
    }
    for occurrence in analysis["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["classification"] == "entity")
    {
        let name = occurrence["name"].as_str().unwrap();
        let (start, end) = match name {
            "item" => (6, 10),
            "i" => (text.find("i =").unwrap(), text.find("$index").unwrap() + 6),
            "n" => (text.find("n =").unwrap(), text.find("$count").unwrap() + 6),
            _ => (body, body),
        };
        assert_eq!(occurrence["target"]["kind"], "Variable");
        assert_eq!(occurrence["target"]["name"], name);
        assert_eq!(occurrence["target"]["span"]["start"], start, "{name}");
        assert_eq!(occurrence["target"]["span"]["end"], end, "{name}");
    }
}

#[test]
fn angular_scope_ac_4_let_forward_self_and_explicit_receiver() {
    assert_eq!(
        names("{{x}} {{this.x}} @let x = x + source; <div>{{x}}</div>{{x}}"),
        ["x", "source"]
    );
    assert_eq!(names("@let x = source; @if (flag) { {{x}} @let x = inner; {{this.x}} } @else { {{x}} } {{x}}"), ["source", "flag", "inner", "x"]);
}

#[test]
fn angular_scope_ac_4_reference_views_and_first_declaration() {
    assert_eq!(
        names("{{ref}} <div #ref></div> {{this.ref}} {{this['ref']}}"),
        ["ref"]
    );
    assert_eq!(names("{{outer}} {{inner}} <ng-template #outer>{{inner}} <span ref-inner></span></ng-template>{{inner}}"), ["inner", "inner"]);
    assert_eq!(
        names("{{x}} <div #x></div><span #x></span>"),
        Vec::<String>::new()
    );
}

#[test]
fn angular_scope_ac_5_html_does_not_close_block_views() {
    assert_eq!(
        names("@if(flag) { <img [alt]=\"root\"><widget/>{{member}} }"),
        ["flag", "root", "member"]
    );
    assert_eq!(
        names("@for (x of xs; track x) { <div><b>{{x}}</b></div>{{x}} }{{x}}"),
        ["xs", "x"]
    );
    for text in [
        "<div>@for (a of b; track a) {<span></div>}",
        "@for (x of xs) { {{x}} }",
        "@for (x of xs; track x; let i = missing) { {{i}} }",
        "@for (x of xs; track x; let i = $index, i = $count) { {{i}} }",
        "@let x = source {{x}}",
        "@if (flag) { {{x}}",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}: {:?}", scan.reads);
        assert!(!scan.gaps.is_empty(), "{text}");
    }
}

#[test]
fn angular_scope_ac_5_non_declaring_containers() {
    assert_eq!(names("@switch (choice) { @case (first) { {{x}} @let x = source; } @default { {{x}} } } {{x}}"), ["choice", "first", "source", "x", "x"]);
    assert_eq!(names("@defer (when ready) { {{x}} @let x = source; } @placeholder { {{x}} } @loading { {{x}} } @error { {{x}} } {{x}}"), ["ready", "source", "x", "x", "x", "x"]);
    assert_eq!(
        names("<ng-content>{{x}} @let x = source;</ng-content>{{x}}"),
        ["source", "x"]
    );
}

#[test]
fn angular_scope_ac_5_literals_comments_and_limits() {
    for text in [
        "@if(flag) { <widget data-boundary=}>{{member}}</widget> }",
        "@if(flag) { <widget data-boundary=}/>{{member}} }",
    ] {
        assert_eq!(names(text), ["flag", "member"]);
    }
    assert_eq!(
        names("@if(flag) { <!-- @let x = hidden; -->@let x = source; {{x}} {{outside}} }"),
        ["flag", "source", "outside"]
    );
    assert_eq!(
        names("<!-- @let x = source; -->{{ '@for (x of xs) {' + title }}"),
        ["title"]
    );
    let text = format!("{}{{{{x}}}}{}", "@if (flag) {".repeat(130), "}".repeat(130));
    let scan = scan_template(&text, 1);
    assert!(scan.reads.is_empty());
    assert!(!scan.gaps.is_empty());
}

#[test]
fn angular_scope_ac_4_declaration_identity_and_first_definition() {
    let text =
        "{{x}} <div #x></div><span #x></span> @if (flag) { {{x}} @let x = source; {{this.x}} }";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    let occurrences = analysis["occurrences"].as_array().unwrap();
    let outer = occurrences.iter().find(|o| o["start"] == 2).unwrap();
    assert_eq!(outer["target"]["span"]["start"], text.find("#x").unwrap());
    let inner = occurrences
        .iter()
        .find(|o| o["start"] == text.find("{{x}} @let").unwrap() + 2)
        .unwrap();
    assert_eq!(inner["target"]["span"]["start"], text.find("@let").unwrap());
    assert_eq!(occurrences.last().unwrap()["classification"], "component");
}

#[test]
fn angular_scope_ac_2_and_3_whitespace_and_keyword_alias_names() {
    assert_eq!(
        names("@for (x\tof\txs; track\tx; let\ti = $index) { {{i}} {{x}} }"),
        ["xs"]
    );
    let text = "@if (flag; as\tas) { {{as}} }";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    assert_eq!(
        analysis["occurrences"][1]["target"]["span"]["start"],
        text.find("\tas").unwrap() + 1
    );
}

#[test]
fn angular_scope_ac_5_disconnected_branches_and_encoded_boundaries_refuse() {
    for text in [
        "@if (flag) {} <b></b> @else { {{member}} }",
        "@for (x of xs; track x) {} text @empty { {{member}} }",
        "&#x7b;{{member}}&#x7d;",
        "@unknown (flag) { {{member}} }",
        "{{ a ** b }}",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}");
        assert!(!scan.gaps.is_empty(), "{text}");
    }
}

#[test]
fn angular_scope_ac_5_failed_structural_region_keeps_independent_views() {
    for body in [
        "{{uncertain}} @let x = source; {{x}}",
        "@if(flag) { {{uncertain}} }",
        "<ng-template>{{uncertain}}</ng-template>",
        "@let x = source & broken; {{uncertain}}",
        "@if(source & broken) { {{uncertain}} }",
    ] {
        let text = format!("{{{{before}}}}<div *ngIf=\"a & b\">{body}</div>{{{{after}}}}");
        let scan = scan_template(&text, 1);
        assert_eq!(
            scan.reads
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["before", "after"]
        );
        assert_eq!(scan.gaps.len(), 1);
    }
}

#[test]
fn angular_scope_ac_5_refusal_coordinates_are_bounded() {
    let text = "{{ this[key] }}\n{{after}}";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    assert_eq!(analysis["refusals"][0]["span"]["start"], 2);
    assert_eq!(
        analysis["refusals"][0]["span"]["end"],
        text.find("}}").unwrap()
    );
    let text = "@for (x of xs) { {{x}} }";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    assert_eq!(analysis["refusals"][0]["span"]["start"], 0);
    assert_eq!(analysis["refusals"][0]["span"]["end"], text.len());
}

#[test]
fn angular_scope_ac_6_trace_coordinates_cover_attributes_and_events() {
    let text = "@let local = source;\n<p title=\"{{local.name}} {{component}}\">{{this?.local}}</p><button (click)=\"save(local, $event); local = candidate\"></button>";
    let analysis = serde_json::to_value(super::scope::analyze(text, 10)).unwrap();
    for occurrence in analysis["occurrences"].as_array().unwrap() {
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
        assert_eq!(
            occurrence["line"],
            10 + text[..start].bytes().filter(|b| *b == b'\n').count()
        );
    }
    assert!(analysis["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["kind"] == "SafePropertyRead" && o["classification"] == "component"));
    assert!(analysis["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["kind"] == "PropertyWrite" && o["classification"] == "entity"));
    assert_eq!(
        names("<div #r=\"{{member}}\" ref-q=\"{{also}}\"></div>{{r}}{{q}}"),
        Vec::<String>::new()
    );
    assert_eq!(names("<p *ngIf=\"'{{uncertain}}'\">{{root}}</p>"), ["root"]);
    assert_eq!(names("<ng-template let-local=\"{{uncertain}}\" [title]=\"root\">{{local}} {{body}}</ng-template>"), ["root", "body"]);
    assert_eq!(names("@let local = source; <p bind-title=\"local + root\"></p><button on-click=\"save(local, $event)\"></button><input bindon-value=\"local\">"), ["source", "root", "save"]);
}

#[test]
fn angular_scope_ac_5_unattached_containers_and_malformed_bindings_refuse() {
    for text in [
        "@placeholder { {{member}} }",
        "@if(flag) { @case(choice) { {{member}} } }",
        "@if(flag) {} @empty { {{member}} }",
        "@if(flag; as invalid-name) { {{member}} }",
        "@for (x of xs; track x; let i-x = $index) { {{member}} }",
        "{{ a + }}\n{{ later }}",
        "@let 1x = source; {{member}}",
        "@let x-y = source; {{member}}",
        "@let x source; {{member}}",
        "@let x = source & broken; {{member}}",
        "@if (source & broken; as x) { {{member}} }",
        "@for (x of source & broken; track x) { {{member}} }",
        "{{a<b}}\n{{later}}",
        "{{{key: member}}}\n{{later}}",
        "{{'</b>' + member}}\n{{later}}",
        "{{before}}<div",
        "{{r}}<div #r",
        "{{r}}<div #r=target",
        "{{before}}<!-- unfinished",
        "{{before}}<div></div",
        "{{before}}<div / broken>",
        "{{user?.}}",
        "{{root}",
        "<p title=\"{{root}\"></p>{{later}}",
        "<p title=\"{{{key: root}}}\"></p>{{later}}",
        "@for ($index of xs; track $index) { {{member}} }",
        "@for (x of xs; track x; track x) { {{member}} }",
        "@for (x of xs; track ) { {{member}} }",
        "@if (; as x) { {{member}} }",
        "@switch (choice) { @case () { {{member}} } }",
        "@switch (choice) { @case (one; two) { {{member}} } }",
        "@defer (when ) { {{member}} }",
        "@defer (when ready; extra) { {{member}} }",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}");
        assert!(!scan.gaps.is_empty(), "{text}");
    }
    for attribute in [
        "[value", "(click", "[(value]", "[()]", "[]", "()", "bind-", "on-", "bindon-",
    ] {
        let text = format!("<p {attribute}=\"uncertain\"></p>{{{{after}}}}");
        let scan = scan_template(&text, 1);
        assert_eq!(
            scan.reads
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["after"],
            "{attribute}"
        );
        assert!(!scan.gaps.is_empty(), "{attribute}");
    }
}

#[test]
fn angular_scope_ac_5_quoted_nested_headers_keep_identity_and_lines() {
    let text = r#"<section>
@let local = choose('x\'; y', source);
@if (
 check('a\'; b');
 as user
) {
 @for (
   item of get([{key: 'comma,; ]'}], local);
   track pick(item, "})");
   let i = $index) {
  {{item}} {{i}} {{user}} {{local}}
 }
}
</section>"#;
    assert_eq!(names(text), ["choose", "source", "check", "get", "pick"]);
    let analysis = serde_json::to_value(super::scope::analyze(text, 10)).unwrap();
    for occurrence in analysis["occurrences"].as_array().unwrap() {
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
        assert_eq!(
            occurrence["line"],
            10 + text[..start].bytes().filter(|b| *b == b'\n').count()
        );
        let target = &occurrence["target"];
        if target["kind"] == "LetDeclaration" {
            assert_eq!(target["span"]["start"], text.find("@let").unwrap());
            assert_eq!(
                target["span"]["end"],
                text.find("source);").unwrap() + "source)".len()
            );
        } else if target["name"] == "item" {
            let start = text.find("item of").unwrap();
            assert_eq!(target["span"]["start"], start);
            assert_eq!(target["span"]["end"], start + 4);
        } else if target["name"] == "user" {
            let start = text.find("as user").unwrap() + 3;
            assert_eq!(target["span"]["start"], start);
            assert_eq!(target["span"]["end"], start + 4);
        }
    }
}

#[test]
fn angular_scope_ac_6_two_way_occurrences_preserve_input_and_event_identity() {
    let text = "@let local = source; <input [(value)]=\"local\"><input bindon-value=\"root\">";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    for name in ["local", "root"] {
        let rows: Vec<_> = analysis["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["name"] == name)
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["event"], false);
        assert_eq!(rows[1]["event"], true);
    }
    assert_eq!(names(text), ["source", "root"]);
}

#[test]
fn angular_scope_ac_5_container_header_occurrences_keep_physical_coordinates() {
    let text = "@switch (\n choice) { @case (\n first) { @let x = source; {{x}} } @default { {{x}} } } @defer (\n when ready) { @let y = source; {{y}} } @placeholder { {{y}} }";
    let analysis = serde_json::to_value(super::scope::analyze(text, 10)).unwrap();
    assert!(analysis["refusals"].as_array().unwrap().is_empty());
    for occurrence in analysis["occurrences"].as_array().unwrap() {
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
        assert_eq!(
            occurrence["line"],
            10 + text[..start].bytes().filter(|b| *b == b'\n').count()
        );
    }
}

#[test]
fn angular_scope_ac_4_reference_declaration_coordinates_include_export_text() {
    for value in ["target", "'target'", "\"target\""] {
        let text = format!("{{{{r}}}}<ng-template ref-r={value}>{{{{r}}}}</ng-template>{{{{r}}}}");
        let analysis = serde_json::to_value(super::scope::analyze(&text, 1)).unwrap();
        let start = text.find("ref-r").unwrap();
        let end = start + "ref-r=".len() + value.len();
        for occurrence in analysis["occurrences"].as_array().unwrap() {
            assert_eq!(occurrence["target"]["kind"], "Reference");
            assert_eq!(occurrence["target"]["span"]["start"], start);
            assert_eq!(occurrence["target"]["span"]["end"], end);
        }
        assert!(names(&text).is_empty());
    }
    let text = "<widget #r=target/>{{r}}";
    let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
    assert_eq!(analysis["occurrences"][0]["target"]["span"]["start"], 8);
    assert_eq!(analysis["occurrences"][0]["target"]["span"]["end"], 17);
    assert!(names("@if(flag) { <widget #r=target/>{{r}} }").contains(&"flag".to_string()));
}

#[test]
fn angular_scope_ac_4_parenthesized_and_object_initializers_keep_self_binding() {
    for text in [
        "@let local = {source, local}; {{local}}",
        "@let local = source; @if ((local); as value) { {{value}} }",
        "@let local = source; {{call?.(local)}} {{items?.[local]}}",
    ] {
        let analysis = serde_json::to_value(super::scope::analyze(text, 1)).unwrap();
        assert!(analysis["refusals"].as_array().unwrap().is_empty());
        for occurrence in analysis["occurrences"].as_array().unwrap() {
            let start = occurrence["start"].as_u64().unwrap() as usize;
            let end = occurrence["end"].as_u64().unwrap() as usize;
            assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
        }
    }
    assert_eq!(names("@let local = {source, local}; {{local}}"), ["source"]);
    for text in [
        r#"<p [title]="'never"></p>{{later}}"#,
        r#"<p [title]='"never'></p>{{later}}"#,
    ] {
        let scan = scan_template(text, 1);
        assert_eq!(
            scan.reads
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["later"]
        );
        assert_eq!(scan.gaps.len(), 1);
    }
}

#[test]
fn angular_scope_ac_6_multiline_attribute_occurrences_keep_source_lines() {
    let text = "@let local = source;\n<p title=\"prefix\n{{\nlocal\n}}\n{{\nroot\n}}\"></p>";
    let analysis = serde_json::to_value(super::scope::analyze(text, 10)).unwrap();
    assert!(analysis["refusals"].as_array().unwrap().is_empty());
    let occurrences = analysis["occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), 3);
    for occurrence in occurrences {
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], occurrence["name"].as_str().unwrap());
        assert_eq!(
            occurrence["line"],
            10 + text[..start].bytes().filter(|b| *b == b'\n').count()
        );
    }
    assert_eq!(occurrences[1]["target"]["kind"], "LetDeclaration");
    assert_eq!(occurrences[2]["classification"], "component");
    assert_eq!(analysis["scan"]["reads"][1]["line"], 16);
}

#[test]
fn angular_scope_ac_5_decoded_tokens_preserve_local_targets_and_spans() {
    let text = "@let local = source; @for (item of items; track item) { <p [title]=\"'Tom&Jerry' + local + item + this['a&amp;b']\">{{ '&unknown&amp;' + local + item + tail }}</p> }";
    assert_eq!(names(text), ["source", "items", "a&b", "tail"]);
    let analysis = serde_json::to_value(super::scope::analyze(text, 7)).unwrap();
    for row in analysis["occurrences"].as_array().unwrap() {
        let start = row["start"].as_u64().unwrap() as usize;
        let end = row["end"].as_u64().unwrap() as usize;
        let name = row["name"].as_str().unwrap();
        assert_eq!(row["line"], 7);
        if name == "a&b" {
            assert_eq!(&text[start..end], "'a&amp;b'");
            assert_eq!(row["classification"], "component");
        } else {
            assert_eq!(&text[start..end], name);
        }
        if matches!(name, "local" | "item") {
            assert_eq!(row["classification"], "entity");
            assert_eq!(row["target"]["name"], name);
        }
    }
}

#[test]
fn angular_scope_ac_5_encoded_token_spans_keep_original_bytes() {
    use super::entities::Context::{AttributeExpression, Interpolation};
    for context in [AttributeExpression, Interpolation] {
        let source = "ca&#116; + this[&quot;a&amp;b&quot;] + tail";
        let reads = super::expr::parse_binding(source, 9, context).unwrap();
        assert_eq!(
            reads
                .iter()
                .map(|r| (&source[r.start..r.end], r.line))
                .collect::<Vec<_>>(),
            [("ca&#116;", 9), ("&quot;a&amp;b&quot;", 9), ("tail", 9)]
        );
    }
}
