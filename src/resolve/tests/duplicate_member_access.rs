use super::*;
use crate::resolve::members::declares_here_for_ref;
use crate::resolve::private_members::{private_member_in_closure, private_member_inaccessible};
use crate::resolve::property_hop::property_hop_target;
use crate::resolve::scope::build_file_contexts;
use std::collections::{HashMap, HashSet};

fn declaration(body: &str, generic: bool) -> String {
    let parameters = if generic { "<T>" } else { "" };
    format!("namespace Dup; class Box{parameters} {{ {body} }}")
}

fn assert_read(a: &str, b: &str, expression: &str, generic: bool, accessible: bool) {
    let box_type = if generic { "Box<int>" } else { "Box" };
    let derived = if generic {
        "class Derived<T> : Box<T> {}"
    } else {
        "class Derived : Box {}"
    };
    let support =
        format!("namespace Dup; class Holder {{ public {box_type} Box {{ get; }} }} {derived}");
    let reader = format!(
        "namespace Dup;\nclass Reader {{\nint Read({box_type} x, Holder holder) => {expression};\n}}"
    );
    for reverse in [false, true] {
        let mut sources = vec![("A.cs", a), ("B.cs", b)];
        if reverse {
            sources.reverse();
        }
        sources.extend([
            ("Support.cs", support.as_str()),
            ("Read.cs", reader.as_str()),
        ]);
        let fragments = fragments_for(&sources);
        let index = build_def_index(&fragments);
        let contexts = build_file_contexts(&fragments, &(HashSet::new(), HashMap::new()), None);
        let r = fragments
            .iter()
            .find(|(file, _)| file == "Read.cs")
            .unwrap()
            .1
            .refs
            .iter()
            .find(|r| r.member.as_deref() == Some("Member"))
            .unwrap();
        let box_idx =
            index.qualified_name_and_arity_to_def[&("Dup.Box".into(), usize::from(generic))];
        assert_eq!(
            private_member_inaccessible(&index, box_idx, r),
            !accessible,
            "{expression}, reverse={reverse}, {a}, {b}"
        );
        if expression == "x.Member" {
            assert_eq!(
                declares_here_for_ref(&index, &contexts, box_idx, r, false, "Read.cs"),
                accessible
            );
        } else if expression == "holder.Box.Member" {
            let context = &contexts["Read.cs"];
            assert_eq!(
                property_hop_target(
                    r,
                    &context.usings,
                    "Dup",
                    &index,
                    &context.aliases,
                    &contexts,
                    "Read.cs"
                ),
                accessible.then_some(box_idx)
            );
        } else {
            let derived_idx = index.qualified_name_and_arity_to_def
                [&("Dup.Derived".into(), usize::from(generic))];
            assert_eq!(
                private_member_in_closure(&index, &contexts, derived_idx, r),
                !accessible
            );
        }
        let graph = resolve_graph(&no_git_root(), &fragments);
        let reads: Vec<_> = graph
            .edges
            .iter()
            .filter_map(|edge| match edge {
                Edge::UsesMember {
                    from_file,
                    from_line,
                    to,
                    member: Some(member),
                    heuristic: false,
                    tier,
                    ..
                } if from_file == "Read.cs" && *from_line == 3 && member == "Member" => {
                    assert_eq!(*tier, None);
                    Some(to.as_str())
                }
                _ => None,
            })
            .collect();
        let expected = if accessible { vec!["Dup.Box"] } else { vec![] };
        assert_eq!(reads, expected, "{expression}, reverse={reverse}, {a}, {b}");
    }
}

fn ordinary_matrix(expression: &str, generic: bool) {
    for property in [false, true] {
        let member = if property {
            "int Member { get; }"
        } else {
            "int Member;"
        };
        let modifier = if expression.contains("Derived") {
            "static "
        } else {
            ""
        };
        for (left, right, accessible) in [
            ("public", "private", true),
            ("private", "public", true),
            ("private", "private", false),
        ] {
            let a = declaration(&format!("{left} {modifier}{member}"), generic);
            let b = declaration(&format!("{right} {modifier}{member}"), generic);
            assert_read(&a, &b, expression, generic, accessible);
        }
    }
}

#[test]
fn duplicate_member_access_ac_1_declaration_names_and_arity() {
    crate::test_process::run_test(None, || {
        for member in ["int Member;", "int Member { get; }"] {
            let private = declaration(&format!("private {member}"), false);
            let absent = declaration("public int Other;", false);
            let public = declaration(&format!("public {member}"), false);
            let generic = declaration(&format!("public {member}"), true);
            for reverse in [false, true] {
                for sibling in [&absent, &generic, &public] {
                    let mut sources = vec![("A.cs", private.as_str()), ("B.cs", sibling.as_str())];
                    if reverse {
                        sources.reverse();
                    }
                    let index = build_def_index(&fragments_for(&sources));
                    let idx = index.qualified_name_and_arity_to_def[&("Dup.Box".into(), 0)];
                    let r = member_ref("Box", Some("x"), "Member", "Dup");
                    assert_eq!(
                        private_member_inaccessible(&index, idx, &r),
                        sibling != &public
                    );
                    assert!(index.member_lists[idx]
                        .private_members
                        .contains(&"Member".into()));
                    assert_eq!(
                        index.member_lists[idx]
                            .accessible_members
                            .contains("Member"),
                        sibling == &public
                    );
                    assert_eq!(index.defs.len(), if sibling == &generic { 2 } else { 1 });
                    if sibling == &generic {
                        let generic_idx =
                            index.qualified_name_and_arity_to_def[&("Dup.Box".into(), 1)];
                        assert!(!private_member_inaccessible(&index, generic_idx, &r));
                    }
                }
            }
        }
    })
}

#[test]
fn duplicate_member_access_ac_2_ordinary_reader_matrix() {
    crate::test_process::run_test(None, || {
        ordinary_matrix("x.Member", false);
    })
}

#[test]
fn duplicate_member_access_ac_3_property_hop_matrix() {
    crate::test_process::run_test(None, || {
        ordinary_matrix("holder.Box.Member", false);
    })
}

#[test]
fn duplicate_member_access_ac_4_base_closure_qualifier_matrix() {
    crate::test_process::run_test(None, || {
        for (expression, generic) in [
            ("Derived.Member", false),
            ("Dup.Derived.Member", false),
            ("Derived<int>.Member", true),
            ("Dup.Derived<int>.Member", true),
        ] {
            ordinary_matrix(expression, generic);
        }
    })
}

#[test]
fn duplicate_member_access_ac_5_explicit_properties_do_not_expose_private_names() {
    crate::test_process::run_test(None, || {
        for (expression, generic) in [
            ("x.Member", false),
            ("holder.Box.Member", false),
            ("Dup.Derived.Member", false),
            ("Derived<int>.Member", true),
        ] {
            let modifier = if expression.contains("Derived") {
                "static "
            } else {
                ""
            };
            let private = declaration(&format!("private {modifier}int Member {{ get; }}"), generic);
            for body in [
                "int IFace.Member => 1;",
                "int IFace.Member => 1; public int Member => 2;",
                "public int Member => 2; int IFace.Member => 1;",
            ] {
                let explicit = declaration(body, generic);
                for (a, b) in [(&private, &explicit), (&explicit, &private)] {
                    assert_read(a, b, expression, generic, body.contains("public"));
                }
            }
        }
    })
}
