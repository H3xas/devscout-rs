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
}

// --- Bounded, single-pass decoding ---------------------

#[test]
fn angular_entity_decoding_ac_1_the_reported_expression_reads_both_operands() {
    assert_eq!(
        names("{{ firstTerm &amp;&amp; ready }}"),
        ["firstTerm", "ready"]
    );
    assert_eq!(names("{{ firstTerm && ready }}"), ["firstTerm", "ready"]);
    assert_eq!(names("{{ a &lt; b }}"), ["a", "b"]);
    assert_eq!(names("{{ a &gt; b }}"), ["a", "b"]);
    assert_eq!(names("{{ a &lt;= b &gt;= c }}"), ["a", "b", "c"]);
}

#[test]
fn angular_entity_decoding_ac_1_named_and_numeric_forms_agree() {
    let literal = ["a", "b"];
    for encoded in [
        "a &#38;&#38; b",
        "a &#x26;&#x26; b",
        "a &#X26;&#X26; b",
        "a &#038;&#0038; b",
    ] {
        let template = format!("{{{{ {encoded} }}}}");
        assert_eq!(names(&template), literal, "{encoded}");
    }
}

#[test]
fn angular_entity_decoding_ac_1_references_decode_in_every_position() {
    assert_eq!(names("{{ ca&#116; }}"), ["cat"], "an identifier byte");
    assert!(names("{{ a &#42;&#42; b }}").is_empty());
    assert!(!gaps("{{ a &#42;&#42; b }}").is_empty());
    assert_eq!(names("{{ &quot;text&quot; }}"), Vec::<String>::new());
    assert_eq!(names("{{ '&quot;' && caption }}"), ["caption"]);
    assert_eq!(names("{{ \"&apos;\" && caption }}"), ["caption"]);
    assert_eq!(names("{{ 'żółw &#233;' && caption }}"), ["caption"]);
    assert_eq!(
        names("{{ &#95;root &#46; member }}"),
        ["_root"],
        "`&#46;` is the chain dot, so `member` is not a root read"
    );
}

#[test]
fn angular_entity_decoding_ac_1_a_decoded_ampersand_is_never_decoded_again() {
    // `&amp;lt;` is the text `&lt;`, not `<`; the bare ampersand it leaves
    // refuses the expression rather than vanishing a second time.
    one_gap("{{ &amp;lt; }}");
    one_gap("{{ &amp;#38; }}");
    assert_eq!(names("{{ '&amp;lt;' }}"), Vec::<String>::new());
}

#[test]
fn angular_entity_decoding_ac_1_the_vocabulary_is_case_sensitive() {
    one_gap("{{ a &AMP; b }}");
    one_gap("{{ a &Lt; b }}");
}

// --- Existing expression paths -------------------------

#[test]
fn angular_entity_decoding_ac_2_each_binding_form_decodes_through_the_lexer() {
    assert_eq!(
        names("<p [title]=\"shown &amp;&amp; ready\"></p>"),
        ["shown", "ready"]
    );
    assert_eq!(
        names("<a (click)=\"pick(item) &amp;&amp; other\"></a>"),
        ["pick", "item", "other"]
    );
    assert_eq!(
        names("<input [(ngModel)]=\"draft &amp;&amp; later\">"),
        ["draft", "later"]
    );
    assert_eq!(
        names("<p *ngIf=\"pending &amp;&amp; ready\"></p>"),
        ["pending", "ready"]
    );
    assert_eq!(
        names("<p>{{ greeting &amp;&amp; name }}</p>"),
        ["greeting", "name"]
    );
    assert_eq!(
        names("<img alt=\"{{ altText &amp;&amp; ready }}\">"),
        ["altText", "ready"]
    );
}

#[test]
fn angular_entity_decoding_ac_2_encoded_delimiters_stay_expression_content() {
    assert_eq!(
        names("<p [title]=\"&quot;quoted&quot; &amp;&amp; caption\"></p>"),
        ["caption"],
        "an encoded quote cannot end the raw attribute"
    );
    assert_eq!(
        names("<p [title]=\"a &lt; b &gt; c\"></p>"),
        ["a", "b", "c"]
    );
    assert_eq!(names("<p>{{ '&gt;&lt;' && caption }}</p>"), ["caption"]);
    assert_eq!(
        names("<p>{{ '&#123;' && '&#125;' && caption }}</p>"),
        ["caption"],
        "encoded braces are literal content, not an interpolation boundary"
    );
}

#[test]
fn angular_entity_decoding_ac_2_locals_still_hide_their_scope() {
    assert_eq!(
        names("<div *ngIf=\"pending &amp;&amp; ready as job\">{{ job }}</div>"),
        ["pending", "ready"]
    );
    assert_eq!(
        names("<li *ngFor=\"let item of items &amp;&amp; more\">{{ item }}</li>"),
        ["items", "more"]
    );
    assert_eq!(
        names("<input #box><p [title]=\"box &amp;&amp; other\">{{ box.a }}</p>"),
        ["other"]
    );
    assert_eq!(
        names("<a (click)=\"go($event, ready &amp;&amp; other)\"></a>"),
        ["go", "ready", "other"]
    );
}

// --- Original source lines -----------------------------

#[test]
fn angular_entity_decoding_ac_3_reads_keep_their_physical_line() {
    let shifted = scan_template("{{ a &amp;&amp; b }}", 10);
    assert_eq!(
        shifted
            .reads
            .iter()
            .map(|r| (r.name.as_str(), r.line))
            .collect::<Vec<_>>(),
        [("a", 10), ("b", 10)]
    );
    assert_eq!(
        reads("{{ a\n  &amp;&amp; b }}"),
        [("a".to_string(), 1), ("b".to_string(), 2)]
    );
    assert_eq!(
        reads("<a\n  [x]=\"one &amp;&amp;\n    two\">"),
        [("one".to_string(), 2), ("two".to_string(), 3)]
    );
}

#[test]
fn angular_entity_decoding_ac_3_an_encoded_newline_moves_no_line() {
    assert_eq!(
        reads("{{ a &#10; &amp;&amp; b }}"),
        [("a".to_string(), 1), ("b".to_string(), 1)]
    );
    assert_eq!(
        reads("{{&#10;first &amp;&amp; second }}"),
        [("first".to_string(), 1), ("second".to_string(), 1)]
    );
    assert_eq!(
        reads("{{ 'x&#10;y' &amp;&amp; caption }}"),
        [("caption".to_string(), 1)],
        "an encoded newline inside a string moves nothing either"
    );
    assert_eq!(
        reads("{{ 'x&#13;y' &amp;&amp; caption }}"),
        [("caption".to_string(), 1)]
    );
    assert_eq!(
        reads("{{ a\n  &#10; &amp;&amp; b }}"),
        [("a".to_string(), 1), ("b".to_string(), 2)],
        "a literal newline still advances the line"
    );
}

#[test]
fn angular_entity_decoding_ac_3_multibyte_output_keeps_the_map_in_step() {
    assert_eq!(
        reads("{{ 'żółw' &amp;&amp; caption && '🐢' && tail }}"),
        [("caption".to_string(), 1), ("tail".to_string(), 1)]
    );
    assert_eq!(
        reads("<p>{{ '🐢' }}&#10;{{ caption }}</p>"),
        [("caption".to_string(), 1)]
    );
}

// --- Whole-expression refusal and recovery -------------

#[test]
fn angular_entity_decoding_ac_4_every_unreadable_declaration_gives_one_gap() {
    for template in [
        "{{ a &nbsp; b }}",
        "{{ a &amp b }}",
        "{{ a &#; b }}",
        "{{ a &#x; b }}",
        "{{ a &#12a; b }}",
        "{{ a &#x1G; b }}",
        "{{ a & ; b }}",
        "{{ a &#99999999999; b }}",
        "{{ a &#0; b }}",
        "{{ a &#x0; b }}",
        "{{ a &#xD800; b }}",
        "{{ a &#x110000; b }}",
        "{{ a &#-1; b }}",
        "{{ a &#+1; b }}",
    ] {
        one_gap(template);
        assert_eq!(names(template), Vec::<String>::new(), "{template}");
    }
}

#[test]
fn angular_entity_decoding_ac_4_a_refused_expression_keeps_no_partial_reads() {
    let t = "<a [title]=\"first &amp;&amp; second &nbsp;\"></a>";
    assert_eq!(gaps(t), [(1, GapReason::UnparsedExpression)]);
    assert_eq!(names(t), Vec::<String>::new());
    assert_eq!(
        reads("<a [title]=\"a &nbsp;\"></a>\n{{ ok }}"),
        [("ok".to_string(), 2)],
        "the scan continues with the next expression"
    );
    assert_eq!(
        gaps("{{ a &nbsp; }}{{ b &amp;&amp; c }}"),
        [(1, GapReason::UnparsedExpression)],
        "one gap for the refused expression only"
    );
    assert_eq!(names("{{ a &nbsp; }}{{ b &amp;&amp; c }}"), ["b", "c"]);
}

#[test]
fn angular_entity_decoding_ac_4_quoted_ampersands_keep_their_reads() {
    for template in [
        "{{ 'text &nbsp; text' && caption }}",
        "<a [x]=\"'&amp' + caption\"></a>",
        "{{ 'Tom&Jerry' + caption }}",
    ] {
        assert_eq!(names(template), ["caption"]);
        assert_eq!(gaps(template), []);
    }
    assert_eq!(
        names("<a [href]=\"'/s?q=' + term + '&page=' + page\"></a>"),
        ["term", "page"]
    );
    one_gap("<a [x]=\"first + '&nosuchentity;'\"></a>");
    one_gap("{{ first + 'unterminated }}");
}

#[test]
fn angular_entity_decoding_ac_4_bare_ampersands_and_literal_operators_stay_content() {
    assert_eq!(names("{{ 'a & b' }}"), Vec::<String>::new());
    assert_eq!(names("{{ 'a && b' && caption }}"), ["caption"]);
    assert_eq!(names("{{ a && b }}"), ["a", "b"]);
    assert_eq!(gaps("{{ 'a & b' }}"), []);
}

#[test]
fn angular_entity_decoding_ac_4_unspaced_conjunction_scanner() {
    for template in ["{{ a&&b }}", "{{ a &&b }}", "{{ a&& b }}"] {
        assert_eq!(names(template), ["a", "b"], "{template}");
    }
    assert_eq!(names("{{ 'a&&b' && caption }}"), ["caption"]);
    assert_eq!(names("{{ 'a && b' }}"), Vec::<String>::new());
    assert_eq!(names("<a (click)=\"a&&=b\"></a>"), ["a", "b"]);
    for template in ["{{ a&&amp;b }}", "{{ a&&#38;b }}", "{{ a&&#x26;b }}"] {
        assert_eq!(names(template), ["a", "b"], "{template}");
    }
    assert_eq!(names("{{ a&&b }}"), names("{{ a && b }}"));
    one_gap("{{ a&&b &nbsp; }}");
    assert_eq!(names("{{ a&&b &nbsp; }}"), Vec::<String>::new());
    one_gap("{{ a&&b &amp }}");
    assert_eq!(names("{{ a&&b }}{{ c &nbsp; }}"), ["a", "b"]);
    assert_eq!(
        gaps("{{ a&&b }}{{ c &nbsp; }}"),
        [(1, GapReason::UnparsedExpression)]
    );
}

#[test]
fn angular_entity_decoding_ac_4_a_decoded_character_outside_the_grammar_refuses() {
    one_gap("{{ a &#64; b }}");
    assert_eq!(names("{{ a &#64; b }}"), Vec::<String>::new());
    assert_eq!(
        gaps("{{ ok }}{{ &#92; }}"),
        [(1, GapReason::UnparsedExpression)]
    );
    assert_eq!(names("{{ ok }}{{ &#92; }}"), ["ok"]);
}
