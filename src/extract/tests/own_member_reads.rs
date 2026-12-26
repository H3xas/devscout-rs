use super::*;

/// The names of `src` recorded as reads, a qualifier with a trailing dot.
fn reads(src: &str) -> Vec<String> {
    extract_src(src)
        .refs
        .into_iter()
        .filter(|r| r.unqualified_read)
        .map(|r| {
            let dot = if r.read_as_qualifier { "." } else { "" };
            format!("{}{dot}", r.member.unwrap())
        })
        .collect()
}

fn count_of(body: &str, name: &str) -> usize {
    reads(&format!("class C<T> {{ {body} }}"))
        .iter()
        .filter(|found| found.trim_end_matches('.') == name)
        .count()
}

#[test]
fn own_member_reads_ac_7_a_name_in_a_value_position_is_recorded() {
    for body in [
        "int Go() => X;",
        "int Go() { return X; }",
        "int Go { get { return X; } }",
        "int _a = X;",
        "int A { get; } = X;",
        "C() : this(X) {}",
        "void Go(int a = X) {}",
        "void Go() { Use(X); }",
        "void Go() { Use(in X); }",
        "void Go() { Use(name: X); }",
        "void Go() { var a = X; }",
        "void Go() { a = X; }",
        "void Go() { a += X; }",
        "void Go() { var a = (X); }",
        "void Go() { var a = (X, 1); }",
        "void Go() { var a = X!; }",
        "void Go() { var a = !X; }",
        "void Go() { var a = -X; }",
        "void Go() { var a = 1 + X; }",
        "void Go() { var a = b ? X : 1; }",
        "void Go() { var a = (int)X; }",
        "void Go() { var a = X as string; }",
        "void Go() { var a = X is string; }",
        "void Go() { var a = X is { } s; }",
        "void Go() { var a = X[0]; }",
        "void Go() { X[0] = 1; }",
        "void Go() { var a = b[X]; }",
        "void Go() { var a = X?.Length; }",
        "void Go() { var a = new int[X]; }",
        "void Go() { var a = new[] { X }; }",
        "void Go() { var a = new { X }; }",
        "void Go() { var a = new { A = X }; }",
        "void Go() { var a = new D { A = X }; }",
        "void Go() { var a = b with { A = X }; }",
        "void Go() { var a = $\"{X}\"; }",
        "void Go() { var a = b switch { 1 => X, _ => 0 }; }",
        "void Go() { var a = X switch { _ => 0 }; }",
        "void Go() { if (X) {} }",
        "void Go() { while (X) {} }",
        "void Go() { do {} while (X); }",
        "void Go() { for (; X;) {} }",
        "void Go() { foreach (var a in X) {} }",
        "void Go() { lock (X) {} }",
        "void Go() { using (X) {} }",
        "void Go() { switch (X) { default: break; } }",
        "void Go() { throw X; }",
        "async Task Go() { await X; }",
        "IEnumerable<int> Go() { yield return X; }",
        "void Go() { Use(() => X); }",
        "void Go() { var a = from b in X select b; }",
        "void Go() { var a = from b in d select X; }",
        "void Go() { var a = from b in d let e = X select e; }",
    ] {
        assert_eq!(count_of(body, "X"), 1, "{body}");
    }
}

#[test]
fn own_member_reads_ac_7_a_name_that_is_only_written_records_nothing() {
    for body in [
        "void Go() { X = 1; }",
        "void Go() { X += 1; }",
        "void Go() { X ??= b; }",
        "void Go() { X++; }",
        "void Go() { --X; }",
        "void Go() { (X, a) = b; }",
        "void Go() { ((X, a), c) = b; }",
        "void Go() { (X) = b; }",
        "void Go() { Use(out X); }",
        "void Go() { Use(ref X); }",
        "void Go() { ref int a = ref X; }",
        "unsafe void Go() { int* a = &X; }",
        "void Go() { foreach ((X, a) in b) {} }",
        "void Go() { var a = new D { X = 1 }; }",
        "void Go() { var a = b with { X = 1 }; }",
    ] {
        assert_eq!(count_of(body, "X"), 0, "{body}");
    }
}

#[test]
fn own_member_reads_ac_7_a_name_that_is_no_value_records_nothing() {
    for body in [
        "X Go(X a) { X b = null; return b; }",
        "void Go() { var a = new X(); }",
        "void Go() { var a = new List<X>(); }",
        "void Go() { var a = (X)b; }",
        "void Go() { var a = b as X; }",
        "void Go() { var a = b is X; }",
        "void Go() { var a = b is X d; }",
        "void Go() { var a = typeof(X); }",
        "void Go() { var a = default(X); }",
        "void Go() { var a = nameof(X); }",
        "void Go() { var a = nameof(X.Length); }",
        "void Go() { X(); }",
        "void Go() { Use(X: 1); }",
        "void Go() { X: goto X; }",
        "void Go() { switch (b) { case X: break; } }",
        "void Go() { var a = b is { X.Length: > 0 }; }",
        "void Go() { var a = b is { X.Y.Length: > 0 } c; }",
        "void Go() { var a = b is not { A: 1, X.Length: > 0 }; }",
        "void Go() { var a = b is { A: { X.Length: 1 } }; }",
        "object Go() => b switch { { X.Length: 1 } => 1, _ => 0 };",
        "void Go() { var a = b is X.Y; }",
        "void Go() { var a = b is not X.Y; }",
        "void Go() { var a = b is X.Y or X.Z; }",
        "void Go() { var a = b is X.Y.Z; }",
        "void Go() { var a = b is X.Box<Item>; }",
        "void Go() { var a = b is X.Box<Item> c; }",
        "void Go() { var a = b is Box<X.Y> c && d; }",
        "void Go() { var a = b is X.Y && c; }",
        "void Go() { var a = b is X.Y == c; }",
        "void Go() { var a = b is X && c; }",
        "void Go() { var a = b is X && c.D?.E == 1; }",
        "void Go() { var a = b is X.Y && c.D?.E == 1; }",
        "void Go() { a.Use(new D<X, (int A, int B)> { [c.E] = (1, 2) }); }",
        "object Go() => Use(() => (I<X, a>)new D<X, a>(c));",
        "object Go() => Arg.Is<I<X<(O o, E e)>>>(l => l.D);",
        "object Go() => Arg.Is<X<(O o, E e)>>(l => l.D);",
        "void Go() { var a = b is (X) || c && d; }",
        "void Go() { switch (b) { case X.Y: break; } }",
        "object Go() => b switch { X.Y => 1, _ => 0 };",
        "object Go() => b switch { (X.Y, _) => 1, _ => 0 };",
        "object Go() => b switch { { A: X.Y } => 1, _ => 0 };",
        "void Go() { foreach (X.Box<Item> a in b) {} }",
        "void Go() { var a = b.X; }",
        "void Go() { var a = b?.X; }",
        "void Go() { var a = new { X = 1 }; }",
        "void Go() { var a = new { X /* a */ = 1 }; }",
        "void Go() { var a = b with { X /* a */ = 1 }; }",
        "void Go() { var a = (X: 1, 2); }",
        "void Go() { foreach (Box<X> a in b) {} }",
        "[Mark(X)] void Go() {}",
        "[Mark(1 + X)] void Go() {}",
        "void Go() {\n#if X\n#endif\n}",
        "void Go() {\n#if X && Y\n#endif\n}",
    ] {
        assert_eq!(count_of(body, "X"), 0, "{body}");
    }
    assert_eq!(
        reads("[Mark(X)] class C : B<X> {} enum E { A, X = A }"),
        Vec::<String>::new()
    );
}

#[test]
fn own_member_reads_ac_7_a_nearer_binding_records_nothing() {
    for body in [
        "void Go(int X) { Use(X); }",
        "void Go() { int X = 1; Use(X); }",
        "void Go() { Use(X => X); }",
        "void Go() { Use((X, a) => X); }",
        "void Go() { Use(delegate (int X) { return X; }); }",
        "void Go() { foreach (var X in b) Use(X); }",
        "void Go() { foreach (var (X, a) in b) Use(X); }",
        "void Go() { Find(out var X); Use(X); }",
        "void Go() { if (b is string X) Use(X); }",
        "void Go() { if (b is var X) Use(X); }",
        "void Go() { if (b is { } X) Use(X); }",
        "void Go() { try {} catch (Exception X) { Use(X); } }",
        "void Go() { var a = from X in b select X; }",
        "void Go() { var a = from c in b let X = c select X; }",
        "void Go() { var a = from c in b group c by c into X select X; }",
        "void Go() { using (var X = b) Use(X); }",
        "void Go() { void X() {} Use(X); }",
        "Func<int, int> _a = X => X;",
        "Func<int, int> _a = b => { foreach (var X in b) Use(X); return 0; };",
        "C(params int[] X) { this.X = X; }",
        "C(int a, params int[] X) : this(X.Length) {}",
        "void Go(params int[] X) { Use(X, X.Length); }",
        "void Go([Mark] params ReadOnlySpan<int> X) { Use(X); }",
        "int this[params int[] X] => X.Length;",
        "void Go() { void Run(params int[] X) { Use(X); } }",
        "Func<int[], int> _a = (params int[] X) => X.Length;",
        "void Go() { if (b is N.Box<Item> X) Use(X); }",
        "void Go() { if (b is N.Box<Item> X && X.Ok) {} }",
        "void Go() { if (b is not N.Box<Item> X) return; Use(X); }",
        "void Go() { switch (b) { case N.Box<Item> X: Use(X); break; } }",
        "object Go() => b switch { N.Box<Item> X => X, _ => 1 };",
        "object Go() => b switch { { A: N.Box<Item> X } => X, _ => 1 };",
        "object Go() => b switch { (N.Box<Item> X, _) => X, _ => 1 };",
        "void Go() { foreach (ref Box<Item> X in b) Use(X); }",
        "void Go() { foreach (Box<Box<Box<Item>>> X in b) Use(X); }",
        "void Go() { foreach (Box<Box<Item>[]> X in b) Use(X); }",
        "void Go() { foreach (ref Box<Box<Box<Item>>> X in b) Use(X); }",
        "void Go() { if (b is not var (X, c)) return; Use(X); }",
        "void Go() { if (b is { } and var (c, (X, _))) Use(X); }",
        "void Go() { foreach ((var a, var (X, c)) in b) Use(X); }",
        "object Go() => (b.A is List<List<(string N, object V)>> X ? Use(X) : c);",
        "event Action X; void Go() { Use(X); }",
        "event Action E { add { var X = value; Use(X); } remove {} }",
    ] {
        assert_eq!(count_of(body, "X"), 0, "{body}");
    }
    assert!(reads("class C(int X) { int Go() => X; }").is_empty());
    assert!(reads("record C(int X) { int Go() => X; }").is_empty());
    assert!(reads("class C(params int[] X) { int Go() => X; }").is_empty());
    assert_eq!(count_of("void Go() { Use(T); }", "T"), 0);
}

#[test]
fn own_member_reads_ac_7_an_accessor_binds_value_and_field() {
    assert_eq!(count_of("int A { set { a = value; } }", "value"), 0);
    assert_eq!(count_of("int A { init => a = value; }", "value"), 0);
    assert_eq!(count_of("int A { get { return value; } }", "value"), 1);
    assert_eq!(count_of("int Go() => value;", "value"), 1);
    assert_eq!(count_of("int A { get => field; }", "field"), 0);
    assert_eq!(count_of("int Go() => field;", "field"), 1);
}

// The grammar gives a member with an error the wrong bounds and names.
#[test]
fn own_member_reads_ac_7_a_member_the_grammar_cannot_read_records_nothing() {
    for body in [
        "int A { set { a = X; b?.D = X; } }",
        "int A { set { a = value; b?.D = value; } }",
        "void Go() { b?.D = 1; Use(X); }",
        "void Go(int X) { b?.D = 1; var c = X; }",
        "void Go(int X) { b?.D = 1; int c = X; if (c > X) Use(X); }",
        "void Go() { if (b is [.., { P: var X }]) Use(X); }",
        "void Go() { var with = X; Use(with); }",
    ] {
        for name in ["X", "value", "with"] {
            assert_eq!(count_of(body, name), 0, "{body}");
        }
    }
    assert_eq!(count_of("void Go() { b?.D = 1; } int A => X;", "X"), 0);
    for source in [
        "static class C { extension(Foo X) { public int N => X.D; public void M() { X.Go(); } } }",
        "static class C { extension<T>(Box<T> X) { public bool N => X.D; int M() { return X; } } }",
        "static class C { extension(Foo X) { int N => 1; int P => 2; } static int B() => X.D; }",
    ] {
        assert!(
            !reads(source).iter().any(|r| r.starts_with('X')),
            "{source}"
        );
    }
    assert_eq!(count_of("int A => X; void Go() { b?.D = 1; }", "X"), 1);
}

#[test]
fn own_member_reads_ac_7_a_using_alias_before_a_dot_records_nothing() {
    assert_eq!(
        reads("using X = N.Y; class C { Y X; Y Z; int Go() => X.Make(Z.Make(), X); }"),
        vec!["Z.", "X"]
    );
}

#[test]
fn own_member_reads_ac_7_a_name_that_may_be_a_type_argument_is_marked() {
    assert_eq!(
        reads("class C { object A() => Use(() => (I<a, X>)new D<a, X>(c)); }"),
        vec!["X.", "c"]
    );
    assert_eq!(
        reads("class C { object A() => Use(new D<(int B, int), E<X>>(c)); }"),
        vec!["c"]
    );
}

#[test]
fn own_member_reads_ac_7_a_name_before_a_dot_is_marked_as_a_qualifier() {
    assert_eq!(
        reads("class C { int X; void Go() { Use(X.Length, X, X?.Length); } }"),
        vec!["X.", "X", "X"]
    );
}

#[test]
fn own_member_reads_ac_7_a_name_bound_in_a_sibling_scope_does_not_withhold() {
    for (body, expected) in [
        ("int Go(object o) => o switch { int X => X, _ => X };", 1),
        ("void Go() { void Run(params int[] X) {} Use(X); }", 1),
        ("void Go() { Use((params int[] X) => 1, X); }", 1),
        ("void Go() { foreach (Box<Item> X in X) {} }", 1),
        ("bool Go(object o) => o is A.B && X.Length > 0;", 1),
        ("bool Go(object o) => o is A && X;", 1),
        ("bool Go(object o) => o is A && X?.B == 1;", 1),
        ("bool Go(object o) => o is A && X?.B == X;", 2),
        ("bool Go() => a < X && X > b;", 2),
        ("object Go() => new D<(int A, int B)>(X.Length);", 1),
        ("bool Go(object o) => o is { A.B: 1 } && X.Length > 0;", 1),
        (
            "bool Go(object o) => o is A.Box<Item> b && X.Length > 0;",
            1,
        ),
        (
            "object Go(object o) => o switch { A.B when X.Ok => X, _ => 1 };",
            2,
        ),
        ("bool Go(object o) => X.Length is > 0 && X is { A: 1 };", 2),
        ("object Go() => (from X in X select X, X);", 2),
        ("object Go() => from a in b from X in X select X;", 1),
        ("object Go() => from a in b let X = X select X;", 1),
        ("void Go() { Use(X); Use(X => X); }", 1),
        ("void Go() { foreach (var X in X) { Use(X); } }", 1),
        (
            "void Go() { foreach (Box<Box<Box<Item>>> X in X) { Use(X); } }",
            1,
        ),
        (
            "void Go() { foreach (Box<Box<Box<Item>>> a in b) { Use(X); } }",
            1,
        ),
        ("void Go() { { int X = 1; Use(X); } Use(X); }", 1),
        ("Func<int, int> _a = X => X; int Go() => X;", 1),
        ("void Go() { if (o is int X) {} Use(X); }", 0),
        ("void Go() { Find(out var X); Use(X); }", 0),
        (
            "void Go(object o) { switch (o) { case int X: Use(X); break; } }",
            0,
        ),
        (
            "object Go() => from X in b join a in d on X equals a select X;",
            0,
        ),
        (
            "object Go() => from a in b group a by a into X select X;",
            0,
        ),
    ] {
        assert_eq!(count_of(body, "X"), expected, "{body}");
    }
}

#[test]
fn own_member_reads_ac_7_a_verbatim_name_is_the_same_name() {
    for body in [
        "int Go(int @X) => X;",
        "int Go(int \\u0058) => X;",
        "int Go(int \\U00000058) => X;",
        "int Go(int X) => @X;",
        "void Go() { Use(@X => X); }",
        "event Action @X; object Go() => X;",
    ] {
        assert_eq!(count_of(body, "X") + count_of(body, "@X"), 0, "{body}");
    }
}

#[test]
fn own_member_reads_ac_7_a_type_parameter_is_no_value() {
    for source in [
        "class C : B { int Go<X>() where X : I<X> => X.Get(); }",
        "class C : B { void Go() { int Run<X>() where X : I<X> => X.Get(); } }",
        "class C<X> : B { int Go() => X.Get(); }",
        "class C<X> { class D : B { int Go() => X.Get(); } }",
    ] {
        assert_eq!(reads(source), Vec::<String>::new(), "{source}");
    }
}
