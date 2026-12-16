use super::*;

// --- The cache pins the TS and C# pair of the four fragment shapes ---

// The untagged discrimination is what keeps one cache file able to hold
// both shapes: read the wrong arm and a whole repo's fragments come back
// silently empty. Both directions are pinned here, on the exact
// serialized bytes.
#[test]
fn any_fragment_round_trips_both_shapes_and_never_reads_one_as_the_other() {
    crate::test_process::run_test(None, || {
        let cs = AnyFragment::Cs(Fragment {
            defs: Vec::new(),
            usings: Vec::new(),
            refs: Vec::new(),
            names: Vec::new(),
            registrations: Vec::new(),
            publishes: Vec::new(),
            handler_registrations: Vec::new(),
            transport: Vec::new(),
        });
        let cs_json = serde_json::to_string(&cs).unwrap();
        assert_eq!(cs_json, r#"{"defs":[],"usings":[],"refs":[],"names":[]}"#);
        assert!(matches!(
            serde_json::from_str::<AnyFragment>(&cs_json).unwrap(),
            AnyFragment::Cs(_)
        ));

        let ts = AnyFragment::Ts(extract::TsFragment {
            ts: 1,
            defs: vec![extract::TsFragmentDef {
                name: "x".into(),
                kind: "const".into(),
                line: 1,
                end_line: 1,
                local: false,
                start_at: None,
                end_at: None,
            }],
            imports: Vec::new(),
            reexports: Vec::new(),
            refs: Vec::new(),
            default: None,
            ..extract::TsFragment::default()
        });
        let ts_json = serde_json::to_string(&ts).unwrap();
        assert_eq!(
            ts_json,
            r#"{"ts":1,"defs":[{"name":"x","kind":"const","line":1,"endLine":1}],"imports":[],"reexports":[],"refs":[]}"#
        );
        assert!(matches!(
            serde_json::from_str::<AnyFragment>(&ts_json).unwrap(),
            AnyFragment::Ts(_)
        ));
        assert_eq!(
            serde_json::from_str::<AnyFragment>(&ts_json).unwrap(),
            ts,
            "and round-trips to the same value"
        );
    })
}

const CS_BYTES: &str = r#"{"defs":[],"usings":[],"refs":[],"names":[]}"#;
const TS_BYTES: &str = r#"{"ts":1,"defs":[{"name":"x","kind":"const","line":1,"endLine":1}],"imports":[],"reexports":[],"refs":[]}"#;

#[test]
fn a_rust_fragment_serializes_exactly_round_trips_and_reads_only_as_rs() {
    crate::test_process::run_test(None, || {
        let rs = AnyFragment::Rs(extract::RsFragment {
            rs: 1,
            items: vec![extract::RsItem {
                name: "fmt".into(),
                kind: "fn".into(),
                path: "Gadget::fmt-1".into(),
                line: 3,
                name_line: 4,
                end_line: 6,
                start_at: None,
                end_at: None,
            }],
            ..extract::RsFragment::default()
        });
        let rs_json = serde_json::to_string(&rs).unwrap();
        assert_eq!(
            rs_json,
            r#"{"rs":1,"items":[{"name":"fmt","kind":"fn","path":"Gadget::fmt-1","line":3,"nameLine":4,"endLine":6}]}"#
        );
        assert_eq!(serde_json::from_str::<AnyFragment>(&rs_json).unwrap(), rs);
        assert!(serde_json::from_str::<extract::TsFragment>(&rs_json).is_err());
        assert!(serde_json::from_str::<Fragment>(&rs_json).is_err());

        for other in [CS_BYTES, TS_BYTES] {
            assert!(serde_json::from_str::<extract::RsFragment>(other).is_err());
            assert!(!matches!(
                serde_json::from_str::<AnyFragment>(other).unwrap(),
                AnyFragment::Rs(_)
            ));
        }
        assert!(matches!(
            serde_json::from_str::<AnyFragment>(CS_BYTES).unwrap(),
            AnyFragment::Cs(_)
        ));
        assert!(matches!(
            serde_json::from_str::<AnyFragment>(TS_BYTES).unwrap(),
            AnyFragment::Ts(_)
        ));
    })
}

#[test]
fn every_rust_fact_key_serializes_in_order_and_reads_only_as_rs() {
    crate::test_process::run_test(None, || {
        let rs = AnyFragment::Rs(extract::RsFragment {
            rs: 1,
            items: vec![extract::RsItem {
                name: "glow".into(),
                kind: "fn".into(),
                path: "Lamp::glow".into(),
                line: 2,
                name_line: 2,
                end_line: 2,
                start_at: None,
                end_at: None,
            }],
            mod_files: vec!["shelf".into()],
            ctors: vec!["Lamp".into()],
            tests: vec!["tests::lit".into()],
            impls: vec![extract::RsImpl {
                scope: "inner".into(),
                self_type: "crate::Lamp".into(),
                items: vec!["Lamp::glow".into()],
                impl_trait: Some("Shine".into()),
            }],
            uses: vec![extract::RsUse {
                scope: "tests".into(),
                block: Some(0),
                path: "super::shelf::dust".into(),
                name: "dust".into(),
                line: 9,
            }],
            blocks: vec![
                extract::RsBlock { parent: None },
                extract::RsBlock { parent: Some(0) },
            ],
            sites: vec![extract::RsSite {
                role: extract::RsRole::Call,
                path: "Self::glow".into(),
                line: 5,
                lines: vec![4, 5],
                scope: "inner".into(),
                block: Some(1),
                self_impl: Some(0),
                self_trait: Some("Shine".into()),
                mac: true,
                at: None,
                ats: Vec::new(),
                method: true,
            }],
            opaque_scopes: vec!["inner".into()],
            mod_paths: vec![
                extract::RsModPath {
                    item: "shelf".into(),
                    path: Some("real.rs".into()),
                },
                extract::RsModPath {
                    item: "inner::gen".into(),
                    path: None,
                },
            ],
        });
        let json = serde_json::to_string(&rs).unwrap();
        assert_eq!(
            json,
            concat!(
                r#"{"rs":1,"items":[{"name":"glow","kind":"fn","path":"Lamp::glow","line":2,"nameLine":2,"endLine":2}],"#,
                r#""modFiles":["shelf"],"ctors":["Lamp"],"tests":["tests::lit"],"#,
                r#""impls":[{"scope":"inner","selfType":"crate::Lamp","items":["Lamp::glow"],"implTrait":"Shine"}],"#,
                r#""uses":[{"scope":"tests","block":0,"path":"super::shelf::dust","name":"dust","line":9}],"#,
                r#""blocks":[{},{"parent":0}],"#,
                r#""sites":[{"role":"call","path":"Self::glow","line":5,"lines":[4,5],"scope":"inner","block":1,"selfImpl":0,"selfTrait":"Shine","mac":true,"method":true}],"opaqueScopes":["inner"],"#,
                r#""modPaths":[{"item":"shelf","path":"real.rs"},{"item":"inner::gen"}]}"#
            )
        );
        assert_eq!(serde_json::from_str::<AnyFragment>(&json).unwrap(), rs);
        assert!(serde_json::from_str::<extract::TsFragment>(&json).is_err());
        assert!(serde_json::from_str::<Fragment>(&json).is_err());
        for other in [CS_BYTES, TS_BYTES] {
            assert!(serde_json::from_str::<extract::RsFragment>(other).is_err());
        }
    })
}

#[test]
fn an_empty_rust_fragment_is_the_tag_and_an_empty_list() {
    crate::test_process::run_test(None, || {
        let json =
            serde_json::to_string(&AnyFragment::from(extract::RsFragment::default())).unwrap();
        assert_eq!(json, r#"{"rs":1,"items":[]}"#);
        assert!(matches!(
            serde_json::from_str::<AnyFragment>(&json).unwrap(),
            AnyFragment::Rs(_)
        ));
    })
}

#[test]
fn a_fragment_without_rs_never_reads_as_rs() {
    crate::test_process::run_test(None, || {
        let item = r#"{"name":"f","kind":"fn","path":"f","line":1,"nameLine":1,"endLine":1}"#;
        for bytes in [
            r#"{"items":[]}"#.to_string(),
            format!(r#"{{"items":[{item}]}}"#),
            format!(r#"{{"ts":1,"items":[{item}]}}"#),
        ] {
            assert!(
                !matches!(
                    serde_json::from_str::<AnyFragment>(&bytes),
                    Ok(AnyFragment::Rs(_))
                ),
                "{bytes} must never read as a Rust fragment"
            );
        }
    })
}
