use super::*;

// --- Edge: shape-per-kind, tag first ---------------------------------

#[test]
fn imports_edge_has_target_not_to() {
    crate::test_process::run_test(None, || {
        let e = Edge::Imports {
            from_file: "F.cs".into(),
            from_line: 1,
            target: "System".into(),
        };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"imports","from_file":"F.cs","from_line":1,"target":"System"}"#
        );
    })
}

#[test]
fn uses_type_edge_shape() {
    crate::test_process::run_test(None, || {
        let e = Edge::UsesType {
            from_file: "F.cs".into(),
            from_line: 1,
            to: "Ns.T".into(),
            to_file: "Ns/T.cs".into(),
            heuristic: false,
            inside: Default::default(),
        };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"uses-type","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs"}"#
        );
    })
}

// The serialized shape in one assertion: `heuristic` is the LAST key, it
// appears only when set, and a precise edge of the same kind is
// byte-for-byte what it was before the tag existed.
#[test]
fn heuristic_flag_is_appended_last_and_omitted_when_false() {
    crate::test_process::run_test(None, || {
        let precise = Edge::UsesMember {
            from_file: "F.cs".into(),
            from_line: 1,
            to: "Ns.T".into(),
            to_file: "Ns/T.cs".into(),
            heuristic: false,
            tier: None,
            member: None,
            source: None,
            overload_signature: None,
            inside: Default::default(),
        };
        assert_eq!(
            serde_json::to_string(&precise).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs"}"#
        );
        let guess = Edge::UsesMember {
            from_file: "F.cs".into(),
            from_line: 1,
            to: "Ns.T".into(),
            to_file: "Ns/T.cs".into(),
            heuristic: true,
            tier: Some(HeuristicTier::Guess),
            member: Some("M".into()),
            source: None,
            overload_signature: None,
            inside: Default::default(),
        };
        assert_eq!(
            serde_json::to_string(&guess).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","heuristic":true,"tier":"guess","member":"M"}"#
        );
        let ext = Edge::UsesMember {
            from_file: "F.cs".into(),
            from_line: 1,
            to: "Ns.T".into(),
            to_file: "Ns/T.cs".into(),
            heuristic: true,
            tier: Some(HeuristicTier::Ext),
            member: Some("M".into()),
            source: None,
            overload_signature: None,
            inside: Default::default(),
        };
        assert_eq!(
            serde_json::to_string(&ext).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","heuristic":true,"tier":"ext","member":"M"}"#
        );
        // And it reads back: an edge written by either runtime round-trips
        // with the flag intact, absent meaning precise -- and now with its
        // tier and member intact too, which is what makes an older graph.json
        // (neither key written) still parse, as two `None`s.
        assert_eq!(
            serde_json::from_str::<Edge>(&serde_json::to_string(&guess).unwrap()).unwrap(),
            guess
        );
        assert_eq!(
            serde_json::from_str::<Edge>(&serde_json::to_string(&ext).unwrap()).unwrap(),
            ext
        );
        assert_eq!(
            serde_json::from_str::<Edge>(&serde_json::to_string(&precise).unwrap()).unwrap(),
            precise
        );
    })
}

// The append ORDER, pinned on its own: `heuristic`, then `tier`, then
// `member`, each omitted when it has nothing to say. A precise edge that
// does name its member -- which is every precise uses-member edge the
// resolver emits -- carries `member` and nothing else, so its bytes gain
// exactly one key over the pre-tier shape.
#[test]
fn uses_member_edge_appends_tier_then_member_after_heuristic_and_omits_both_when_precise() {
    crate::test_process::run_test(None, || {
        let precise = Edge::uses_member(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            None,
        );
        assert_eq!(
            serde_json::to_string(&precise).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","member":"M"}"#
        );
        assert!(!precise.is_heuristic(), "no tier means no guess");
        assert_eq!(precise.tier(), None);

        for (tier, word) in [(HeuristicTier::Ext, "ext"), (HeuristicTier::Guess, "guess")] {
            let e = Edge::uses_member(
                "F.cs".into(),
                1,
                "Ns.T".into(),
                "Ns/T.cs".into(),
                Some("M".into()),
                Some(tier),
            );
            assert_eq!(
                serde_json::to_string(&e).unwrap(),
                format!(
                    r#"{{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","heuristic":true,"tier":"{word}","member":"M"}}"#
                ),
                "heuristic, then tier, then member"
            );
            // The constructor is what makes the flag and the tier one fact:
            // pass a tier and the edge is a guess, pass none and it is not.
            assert!(e.is_heuristic());
            assert_eq!(e.tier(), Some(tier));
        }

        // The two kinds that carry the flag but no tier answer `None` rather
        // than guessing on the reader's behalf.
        assert_eq!(
            Edge::UsesType {
                from_file: "F.cs".into(),
                from_line: 1,
                to: "Ns.T".into(),
                to_file: "Ns/T.cs".into(),
                heuristic: true,
                inside: Default::default(),
            }
            .tier(),
            None
        );
    })
}

// `source` appends after `member`, omitted for every edge the ladder or a
// heuristic tier builds (`Edge::uses_member`), and present, never heuristic,
// never tiered, for a compiler-vouched edge (`Edge::uses_member_semantic`).
#[test]
fn uses_member_semantic_appends_source_last_and_carries_neither_heuristic_nor_tier() {
    crate::test_process::run_test(None, || {
        let ladder = Edge::uses_member(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            None,
        );
        assert!(
            !serde_json::to_string(&ladder).unwrap().contains("source"),
            "an ordinary uses-member edge omits `source` entirely"
        );

        let confirmed = Edge::uses_member_semantic(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            SemanticProvenance::Semantic,
            None,
        );
        assert!(!confirmed.is_heuristic());
        assert_eq!(confirmed.tier(), None);
        assert_eq!(confirmed.provenance(), Some(SemanticProvenance::Semantic));
        assert_eq!(
            serde_json::to_string(&confirmed).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","member":"M","source":"semantic"}"#
        );

        let discovered = Edge::uses_member_semantic(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            SemanticProvenance::SemanticDiscovered,
            None,
        );
        assert_eq!(
            discovered.provenance(),
            Some(SemanticProvenance::SemanticDiscovered)
        );
        assert!(serde_json::to_string(&discovered)
            .unwrap()
            .ends_with(r#""source":"semantic-discovered"}"#));

        assert_eq!(
            serde_json::from_str::<Edge>(&serde_json::to_string(&confirmed).unwrap()).unwrap(),
            confirmed
        );
    })
}

// `overload_signature` appends LAST, after `source`, and travels only with a
// compiler-vouched edge whose own admitted occurrence actually named one --
// the exact identity that keeps two same-line overloads of one member
// distinguishable once projected onto the graph.
#[test]
fn overload_signature_appends_last_after_source_and_is_omitted_when_absent() {
    crate::test_process::run_test(None, || {
        let no_signature = Edge::uses_member_semantic(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            SemanticProvenance::Semantic,
            None,
        );
        assert!(
            !serde_json::to_string(&no_signature)
                .unwrap()
                .contains("overload_signature"),
            "an admitted occurrence naming no overload signature must not write the key at all"
        );

        let with_signature = Edge::uses_member_semantic(
            "F.cs".into(),
            1,
            "Ns.T".into(),
            "Ns/T.cs".into(),
            Some("M".into()),
            SemanticProvenance::Semantic,
            Some("(bool)->void".into()),
        );
        assert_eq!(
            serde_json::to_string(&with_signature).unwrap(),
            r#"{"kind":"uses-member","from_file":"F.cs","from_line":1,"to":"Ns.T","to_file":"Ns/T.cs","member":"M","source":"semantic","overload_signature":"(bool)->void"}"#
        );
        assert_eq!(
            serde_json::from_str::<Edge>(&serde_json::to_string(&with_signature).unwrap()).unwrap(),
            with_signature
        );
    })
}

#[test]
fn ambiguous_edge_shape() {
    crate::test_process::run_test(None, || {
        let e = Edge::Ambiguous {
            origin: "uses-type".into(),
            from_file: "F.cs".into(),
            from_line: 4,
            raw: "Money".into(),
            candidates: vec![Candidate {
                id: "A.Money".into(),
                file: "A/Money.cs".into(),
            }],
            candidate_count: 2,
        };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"ambiguous","origin":"uses-type","from_file":"F.cs","from_line":4,"raw":"Money","candidates":[{"id":"A.Money","file":"A/Money.cs"}],"candidate_count":2}"#
        );
    })
}

// --- Stats: fixed edges_by_kind order ---------------------------------

#[test]
fn edges_by_kind_field_order_is_fixed_not_alphabetical() {
    crate::test_process::run_test(None, || {
        let s = EdgesByKind {
            inherits: 1,
            uses_type: 2,
            imports: 3,
            uses_member: 4,
            ctor_di: 5,
            implements: 6,
            overrides: 7,
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            r#"{"inherits":1,"uses-type":2,"imports":3,"uses-member":4,"ctor-di":5,"implements":6,"overrides":7}"#
        );
    })
}

// The four TS counts land AFTER `ctor-di`, in this order, and
// only when the repo carries a TS fragment at all: a C#-only repo's stats
// block keeps the exact bytes the assertion above pins.
#[test]
fn edges_by_kind_appends_the_four_ts_counts_after_ctor_di_when_present() {
    crate::test_process::run_test(None, || {
        let s = EdgesByKind {
            inherits: 1,
            uses_type: 2,
            imports: 3,
            uses_member: 4,
            ctor_di: 5,
            implements: 10,
            overrides: 11,
            import: Some(6),
            call: Some(7),
            jsx_use: Some(8),
            dispatch: Some(9),
            bus_hop: None,
            value_use: None,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            r#"{"inherits":1,"uses-type":2,"imports":3,"uses-member":4,"ctor-di":5,"implements":10,"overrides":11,"import":6,"call":7,"jsx-use":8,"dispatch":9}"#
        );
    })
}

// --- TS import edge: `via` then `bound_defs`, each only when present -----

fn ts_import(via: Option<&str>, bound_defs: &[&str]) -> Edge {
    Edge::Import {
        from_file: "app/use.ts".into(),
        from_line: 3,
        target: "../lib".into(),
        to_file: "lib/a.ts".into(),
        via: via.map(Into::into),
        bound_defs: bound_defs.iter().map(|d| (*d).to_string()).collect(),
        inside: Default::default(),
    }
}

#[test]
fn import_edge_writes_bound_defs_last() {
    crate::test_process::run_test(None, || {
        let json = serde_json::to_string(&ts_import(
            Some("lib/index.ts"),
            &["lib/a.ts#alpha", "lib/a.ts#beta"],
        ))
        .unwrap();
        assert_eq!(
            json,
            r#"{"kind":"import","from_file":"app/use.ts","from_line":3,"target":"../lib","to_file":"lib/a.ts","via":"lib/index.ts","bound_defs":["lib/a.ts#alpha","lib/a.ts#beta"]}"#
        );
    })
}

#[test]
fn import_edge_omits_empty_bound_defs() {
    crate::test_process::run_test(None, || {
        let json = serde_json::to_string(&ts_import(None, &[])).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"import","from_file":"app/use.ts","from_line":3,"target":"../lib","to_file":"lib/a.ts"}"#
        );
    })
}

#[test]
fn import_edge_without_bound_defs_reads_as_binding_nothing() {
    crate::test_process::run_test(None, || {
        let e: Edge = serde_json::from_str(
        r#"{"kind":"import","from_file":"app/use.ts","from_line":3,"target":"../lib","to_file":"lib/a.ts","via":"lib/index.ts"}"#,
    )
    .unwrap();
        assert_eq!(e, ts_import(Some("lib/index.ts"), &[]));
    })
}
