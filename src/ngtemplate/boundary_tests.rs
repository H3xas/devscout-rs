use super::{scan_template, GapReason};

#[test]
fn angular_boundaries_ac_3_contextual_delimiters() {
    for text in [
        "{{ '}}' + title }}",
        "{{ {key: title} }}",
        "{{ call({key: title}) }}",
        "<p title=\"{{a<b}}\"></p>",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.gaps.is_empty(), "{text}: {:?}", scan.gaps);
        assert!(!scan.reads.is_empty(), "{text}");
    }
    for text in ["{{a<b}}", "{{ '<b>' + title }}", "{{{key: title}}}"] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}");
        assert_eq!(scan.gaps.len(), 1, "{text}");
    }
}

#[test]
fn angular_boundaries_ac_4_damaged_quote_recovers_one_valid_region() {
    for separator in [" ", "\n"] {
        for text in [
            format!("{{{{ 'a }}}}{separator}{{{{ later }}}}"),
            format!("<p title=\"{{{{ 'a }}}}{separator}{{{{ later }}}}\"></p>"),
        ] {
            let scan = scan_template(&text, 8);
            assert_eq!(
                scan.reads
                    .iter()
                    .map(|r| (r.name.as_str(), r.line))
                    .collect::<Vec<_>>(),
                [("later", 8 + usize::from(separator == "\n"))],
                "{text}"
            );
            assert_eq!(scan.gaps.len(), 1, "{text}");
            assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
        }
    }
}

#[test]
fn angular_boundaries_ac_4_literal_blocks_and_unsafe_recovery() {
    let scan = scan_template("{{ '@if (x) {' }} @if (ready) { {{ title }} }", 1);
    assert!(scan.gaps.is_empty());
    assert_eq!(
        scan.reads
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["ready", "title"]
    );
    for text in [
        "{{ 'a }} {{ later + }}",
        "{{ (a] }} {{ later }}",
        "@if (ready) { {{ 'a }} {{ later }}",
        "<p title=\"{{ 'a }} {{ later }}",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}");
        assert_eq!(scan.gaps.len(), 1, "{text}");
    }
}

#[test]
fn angular_boundaries_ac_5_inline_original_bytes_and_physical_lines() {
    let raw = "π😀 {{ '\\n' + title }}\n{{ later }}";
    let mapped = super::origin::Inline::new(raw, 31, 7).unwrap();
    let analysis = mapped.analyze();
    let value = serde_json::to_value(&analysis).unwrap();
    for (i, name) in ["title", "later"].into_iter().enumerate() {
        let occurrence = &value["occurrences"][i];
        let start = occurrence["start"].as_u64().unwrap() as usize;
        let end = occurrence["end"].as_u64().unwrap() as usize;
        assert_eq!(&raw[start - 31..end - 31], name);
        assert_eq!(occurrence["line"], 7 + i);
    }
    assert!(super::origin::Inline::new("\\u007b", 0, 1).is_none());
}

#[test]
fn angular_boundaries_ac_5_entities_targets_and_original_refusal_ranges() {
    let raw = "@let local = title;\r\nπ😀 {{ local }} <p title=\"{{ '\\n' + &quot;}}&quot; + title }}\"></p>\r\n{{ 'a }} {{ later }}";
    let origin = super::origin::Inline::new(raw, 43, 9).unwrap();
    let value = serde_json::to_value(origin.analyze()).unwrap();
    let occurrences = value["occurrences"].as_array().unwrap();
    let local = occurrences.iter().find(|o| o["name"] == "local").unwrap();
    assert_eq!(local["classification"], "entity");
    let target = &local["target"]["span"];
    let start = target["start"].as_u64().unwrap() as usize - 43;
    let end = target["end"].as_u64().unwrap() as usize - 43;
    assert_eq!(&raw[start..end], "@let local = title");
    let later = occurrences.iter().find(|o| o["name"] == "later").unwrap();
    assert_eq!(later["line"], 11);
    assert_eq!(value["refusals"].as_array().unwrap().len(), 1);
    let refusal = &value["refusals"][0]["span"];
    let start = refusal["start"].as_u64().unwrap() as usize - 43;
    let end = refusal["end"].as_u64().unwrap() as usize - 43;
    assert_eq!(&raw[start..end], "{{ 'a }}");
    assert!(!occurrences
        .iter()
        .any(|o| o["start"].as_u64().unwrap() >= (start + 43) as u64
            && o["start"].as_u64().unwrap() < (end + 43) as u64));
}

#[test]
fn angular_boundaries_ac_4_invalid_entities_refuse_only_the_claimed_attribute_region() {
    for text in [
        "<p title=\"{{ first + &nosuchentity; }} {{ later }}\"></p>",
        "<p title=\"{{ first + '&#0;' }} {{ later }}\"></p>",
    ] {
        let scan = scan_template(text, 1);
        assert_eq!(
            scan.reads
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["later"],
            "{text}"
        );
        assert_eq!(scan.gaps.len(), 1, "{text}");
    }
}

#[test]
fn angular_boundaries_ac_4_many_encoded_quote_claims_share_the_source_index() {
    let text = format!(
        "<p title=\"{}\"></p>",
        "{{ &quot;}}&quot; + title }}".repeat(10_000)
    );
    let scan = scan_template(&text, 1);
    assert!(scan.gaps.is_empty());
    assert_eq!(scan.reads.len(), 10_000);
}

#[test]
fn angular_boundaries_ac_4_decoded_quote_error_cannot_expose_literal_interpolations() {
    for text in [
        "<p title=\"{{ &quot; }} {{ hidden }} &#0; &quot; + title }}\"></p>",
        "<p title=\"{{ 'a &#92;' }} {{ hidden }} &#0; ' + title }}\"></p>",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}: {:?}", scan.reads);
        assert_eq!(scan.gaps.len(), 1);
    }
}

#[test]
fn angular_boundaries_ac_4_recovery_preserves_intervening_structure() {
    for quote in ["'", "\""] {
        for separator in [" ", "\nπ😀 "] {
            for suffix in [
                "<input #ref>{{ ref }}",
                "<div #ref></div>{{ ref }}",
                "<ng-template #ref />{{ ref }}",
                "@let later = title; {{ later }}",
                "<!-- {{ hidden }} -->{{ title }}",
                "<script>{{ hidden }}</script>{{ title }}",
                "<style>{{ hidden }}</style>{{ title }}",
                "@if (ready) { {{ title }} }",
                "@for (item of items; track item) { {{ item }} }",
                "<b>{{ title }}</b>",
            ] {
                let text = format!("{{{{ {quote}a }}}}{separator}{suffix}");
                let scan = scan_template(&text, 7);
                assert_eq!(scan.gaps.len(), 1, "{text}: {:?}", scan.gaps);
                assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
                assert!(
                    scan.reads
                        .iter()
                        .all(|r| !["ref", "later", "hidden", "item"].contains(&r.name.as_str())),
                    "{text}: {:?}",
                    scan.reads
                );
                let expected: &[&str] = if suffix.starts_with('@') {
                    &[]
                } else if suffix.contains("title") {
                    &["title"]
                } else {
                    &[]
                };
                assert_eq!(
                    scan.reads
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>(),
                    expected,
                    "{text}"
                );
                assert!(scan
                    .reads
                    .iter()
                    .all(|r| r.line == 7 + usize::from(separator.contains('\n'))));
                let raw = serde_json::to_string(&text).unwrap();
                let inline = super::origin::Inline::new(&raw[1..raw.len() - 1], 18, 3).unwrap();
                assert_eq!(
                    inline
                        .analyze()
                        .scan
                        .reads
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>(),
                    expected,
                    "inline {text}"
                );
            }
        }
    }
}

#[test]
fn angular_boundaries_ac_4_attribute_recovery_keeps_markup_as_literal_content() {
    for literal in ["<input #ref>", "<!--", "@let local = title;", "}"] {
        let text = format!("<p title=\"{{{{ 'a }}}}{literal}{{{{ later }}}}\"></p>");
        let scan = scan_template(&text, 1);
        assert_eq!(scan.gaps.len(), 1, "{text}");
        assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
        assert_eq!(
            scan.reads
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["later"],
            "{text}"
        );
    }
}

#[test]
fn angular_boundaries_ac_4_damaged_prefix_cannot_hide_structure() {
    for text in [
        "{{ 'a <input #ref> }} {{ ref }}",
        "{{ 'a <!-- }} {{ hidden }} -->{{ title }}",
        "{{ 'a <script> }} {{ hidden }}</script>{{ title }}",
        "{{ 'a @let later = title; }} {{ later }}",
    ] {
        let scan = scan_template(text, 1);
        assert!(scan.reads.is_empty(), "{text}: {:?}", scan.reads);
        assert_eq!(scan.gaps.len(), 1, "{text}");
        assert_eq!(scan.gaps[0].reason, GapReason::UnparsedExpression);
    }
}
