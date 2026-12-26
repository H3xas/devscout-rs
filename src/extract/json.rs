use super::lookup_facts::LookupFacts;
use super::ts_fragment_types::TsFragment;
use super::types::{
    DefRecord, Extraction, Fact, HandlerRegistrationRecord, NameRecord, PublishRecord, RefRecord,
    UsingRecord,
};

// Hand-rolled JSON value + pretty printer matching
// `JSON.stringify(value, null, 2)` byte-for-byte (2-space indent, no
// trailing commas, empty arrays/objects collapse to `[]`/`{}` on one line)
// -- no serde dependency, per the same "no new dependency" rule
// parse.rs's spans_json already follows. Generalized here (unlike
// spans_json's fixed six-field record) because extraction records are
// heterogeneous (optional fields, nested arrays of objects).
pub(super) enum Json {
    Null,
    Bool(bool),
    Num(usize),
    /// A SIGNED number, for the one field that can be negative: an extension
    /// entry's `arityMax`, where -1 is the unbounded-`params` sentinel,
    /// written as a plain JSON number.
    Int(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
    /// Same encoding as `Obj`, for the one record whose keys are DATA rather
    /// than a fixed schema: a def's `methodReturns`. Insertion order is
    /// significant (first-declaration source order), so this is a Vec of
    /// pairs, never a sorted map.
    Map(Vec<(String, Json)>),
}

impl Json {
    fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => out.push_str(&n.to_string()),
            Json::Int(n) => out.push_str(&n.to_string()),
            Json::Str(s) => out.push_str(&json_string(s)),
            Json::Arr(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                let pad = "  ".repeat(indent + 1);
                let last = items.len() - 1;
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad);
                    item.write(out, indent + 1);
                    if i != last {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            Json::Obj(fields) => {
                write_object(out, indent, fields.iter().map(|(k, v)| (*k, v)));
            }
            Json::Map(entries) => {
                write_object(out, indent, entries.iter().map(|(k, v)| (k.as_str(), v)));
            }
        }
    }
}

fn write_object<'a>(
    out: &mut String,
    indent: usize,
    fields: impl ExactSizeIterator<Item = (&'a str, &'a Json)>,
) {
    if fields.len() == 0 {
        out.push_str("{}");
        return;
    }
    out.push_str("{\n");
    let pad = "  ".repeat(indent + 1);
    let last = fields.len() - 1;
    for (i, (k, v)) in fields.enumerate() {
        out.push_str(&pad);
        out.push_str(&json_string(k));
        out.push_str(": ");
        v.write(out, indent + 1);
        if i != last {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str(&"  ".repeat(indent));
    out.push('}');
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[allow(
    clippy::too_many_lines,
    reason = "one ordered pass listing every DefRecord field in the shape the JSON output promises"
)]
pub(super) fn def_to_json(d: &DefRecord) -> Json {
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("id", Json::Str(d.id.clone())),
        ("name", Json::Str(d.name.clone())),
        ("namespace", Json::Str(d.namespace.clone())),
        ("kind", Json::Str(d.kind.clone())),
        ("line", Json::Num(d.line)),
        (
            "methods",
            Json::Arr(d.methods.iter().map(|m| Json::Str(m.clone())).collect()),
        ),
    ];
    // Appended last, in declaration order, each only when non-empty.
    if !d.properties.is_empty() {
        fields.push((
            "properties",
            Json::Arr(d.properties.iter().map(|p| Json::Str(p.clone())).collect()),
        ));
    }
    if !d.fields.is_empty() {
        fields.push((
            "fields",
            Json::Arr(d.fields.iter().map(|f| Json::Str(f.clone())).collect()),
        ));
    }
    if !d.method_returns.is_empty() {
        fields.push((
            "methodReturns",
            Json::Map(
                d.method_returns
                    .iter()
                    .map(|(k, v)| (k.clone(), Json::Str(v.clone())))
                    .collect(),
            ),
        ));
    }
    // Appended after the properties/fields/methodReturns trio, entry keys in
    // the serialized order (name, thisType, arityMin, arityMax, thisArgs,
    // typeParamCount), omitted when empty. `thisArgs` is present only on a
    // generic this-parameter.
    if !d.extension_methods.is_empty() {
        fields.push((
            "extensionMethods",
            Json::Arr(
                d.extension_methods
                    .iter()
                    .map(|e| {
                        let mut kv: Vec<(&'static str, Json)> = vec![
                            ("name", Json::Str(e.name.clone())),
                            ("thisType", Json::Str(e.this_type.clone())),
                            ("arityMin", Json::Num(e.arity_min)),
                            ("arityMax", Json::Int(e.arity_max)),
                        ];
                        if let Some(args) = &e.this_args {
                            kv.push((
                                "thisArgs",
                                Json::Arr(args.iter().map(|a| Json::Str(a.clone())).collect()),
                            ));
                        }
                        kv.push(("typeParamCount", Json::Num(e.type_param_count)));
                        Json::Obj(kv)
                    })
                    .collect(),
            ),
        ));
    }
    // Appended after extensionMethods.
    if !d.bases.is_empty() {
        fields.push((
            "bases",
            Json::Arr(d.bases.iter().map(|b| Json::Str(b.clone())).collect()),
        ));
    }
    // Appended after bases, before testMethods, each only when non-empty.
    if !d.type_params.is_empty() {
        fields.push((
            "typeParams",
            Json::Arr(d.type_params.iter().map(|t| Json::Str(t.clone())).collect()),
        ));
    }
    if !d.base_generic_args.is_empty() {
        fields.push((
            "baseGenericArgs",
            Json::Map(
                d.base_generic_args
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            Json::Arr(v.iter().map(|a| Json::Str(a.clone())).collect()),
                        )
                    })
                    .collect(),
            ),
        ));
    }
    // Appended after baseTypeArgs, same non-empty gate: the messages a
    // type's own properties wrap, which its base list never names.
    if !d.property_message_args.is_empty() {
        fields.push((
            "propertyMessageArgs",
            Json::Arr(
                d.property_message_args
                    .iter()
                    .map(|a| Json::Str(a.clone()))
                    .collect(),
            ),
        ));
    }
    // Appended after baseGenericArgs, same non-empty gate but keyed to a
    // base carrying a NESTED generic argument -- a base whose arguments are
    // all flat has nothing new to say here and contributes no key.
    if !d.base_type_args.is_empty() {
        fields.push((
            "baseTypeArgs",
            Json::Map(
                d.base_type_args
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            Json::Arr(v.iter().map(|a| Json::Str(a.clone())).collect()),
                        )
                    })
                    .collect(),
            ),
        ));
    }
    // Appended after baseTypeArgs.
    if !d.test_methods.is_empty() {
        fields.push((
            "testMethods",
            Json::Arr(
                d.test_methods
                    .iter()
                    .map(|t| Json::Str(t.clone()))
                    .collect(),
            ),
        ));
    }
    // Appended after testMethods, entry keys in source order.
    if !d.property_types.is_empty() {
        fields.push((
            "propertyTypes",
            Json::Map(
                d.property_types
                    .iter()
                    .map(|(name, fact)| (name.clone(), fact_to_json(fact)))
                    .collect(),
            ),
        ));
    }
    // Appended LAST of all, after propertyTypes, entry keys in source order.
    if !d.method_return_args.is_empty() {
        fields.push((
            "methodReturnArgs",
            Json::Map(
                d.method_return_args
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            Json::Arr(v.iter().map(|a| Json::Str(a.clone())).collect()),
                        )
                    })
                    .collect(),
            ),
        ));
    }
    // Appended LAST of all, after methodReturnArgs, on a delegate only.
    if let Some(sig) = &d.delegate_signature {
        fields.push((
            "delegateSignature",
            Json::Obj(vec![
                ("returns", Json::Str(sig.returns.clone())),
                (
                    "typeParams",
                    Json::Arr(
                        sig.type_params
                            .iter()
                            .map(|u| Json::Str(u.clone()))
                            .collect(),
                    ),
                ),
            ]),
        ));
    }
    if !d.private_members.is_empty() {
        fields.push((
            "privateMembers",
            Json::Arr(d.private_members.iter().cloned().map(Json::Str).collect()),
        ));
    }
    // Appended LAST of all, after privateMembers, only when the def declares
    // an explicit interface implementation. The name order is the extractor's
    // first-declaration order and each position list is ascending.
    if !d.explicit_overloads.is_empty() {
        fields.push((
            "explicitOverloads",
            Json::Map(
                d.explicit_overloads
                    .iter()
                    .map(|(name, positions)| {
                        (
                            name.clone(),
                            Json::Arr(positions.iter().copied().map(Json::Num).collect()),
                        )
                    })
                    .collect(),
            ),
        ));
    }
    if !d.lookup.is_empty() {
        fields.push(("lookupFacts", lookup_facts_to_json(&d.lookup)));
    }
    Json::Obj(fields)
}

// The key order of the serde form `FragDef` writes.
fn lookup_facts_to_json(facts: &LookupFacts) -> Json {
    let names = [
        ("byRefMethods", &facts.by_ref_methods),
        ("notInherited", &facts.not_inherited),
        ("parameters", &facts.parameters),
        ("misplaced", &facts.misplaced),
    ];
    let marks = [
        ("partial", facts.partial),
        ("unread", facts.unread),
        ("respelledBase", facts.respelled_base),
    ];
    let names = names.into_iter().filter(|(_, names)| !names.is_empty());
    let marks = marks.into_iter().filter(|(_, set)| *set);
    let names = names.map(|(key, names)| {
        (
            key,
            Json::Arr(names.iter().cloned().map(Json::Str).collect()),
        )
    });
    Json::Obj(
        names
            .chain(marks.map(|(key, set)| (key, Json::Bool(set))))
            .collect(),
    )
}

// One declared type fact: `{type}`, or `{type, args}` when the declared type
// carried a top-level type-argument list. Field order is significant, and
// `args` is omitted when absent.
fn fact_to_json(fact: &Fact) -> Json {
    let mut fields: Vec<(&'static str, Json)> = vec![("type", Json::Str(fact.type_name.clone()))];
    if let Some(args) = &fact.args {
        fields.push((
            "args",
            Json::Arr(args.iter().map(|a| Json::Str(a.clone())).collect()),
        ));
    }
    if let Some(qualified) = &fact.qualified_type {
        fields.push(("qualifiedType", Json::Str(qualified.clone())));
    }
    Json::Obj(fields)
}

fn using_to_json(u: &UsingRecord) -> Json {
    match u {
        UsingRecord::Alias {
            alias,
            target,
            global,
            namespace,
        } => with_namespace(
            vec![
                ("alias", Json::Str(alias.clone())),
                ("target", Json::Str(target.clone())),
                ("global", Json::Bool(*global)),
            ],
            namespace,
        ),
        UsingRecord::Plain {
            text,
            global,
            namespace,
        } => with_namespace(
            vec![
                ("text", Json::Str(text.clone())),
                ("global", Json::Bool(*global)),
            ],
            namespace,
        ),
    }
}

fn with_namespace(mut fields: Vec<(&'static str, Json)>, namespace: &str) -> Json {
    if !namespace.is_empty() {
        fields.push(("namespace", Json::Str(namespace.to_string())));
    }
    Json::Obj(fields)
}

fn ref_to_json(r: &RefRecord) -> Json {
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("kind", Json::Str(r.kind.clone())),
        ("name", Json::Str(r.name.clone())),
    ];
    if let Some(q) = &r.qualified {
        fields.push(("qualified", Json::Str(q.clone())));
    }
    if let Some(m) = &r.member {
        fields.push(("member", Json::Str(m.clone())));
    }
    fields.push(("line", Json::Num(r.line)));
    fields.push((
        "namespace",
        match &r.namespace {
            Some(ns) => Json::Str(ns.clone()),
            None => Json::Null,
        },
    ));
    if let Some(arity) = r.type_arg_count {
        fields.push(("typeArgCount", Json::Num(arity)));
    }
    // Both appended last, in that order, and only when set.
    if r.generic {
        fields.push(("generic", Json::Bool(true)));
    }
    if let Some(rt) = &r.receiver_type {
        fields.push(("receiverType", Json::Str(rt.clone())));
    }
    // Appended after receiverType, and only when the access was a callee. The
    // test is presence, not truthiness: argCount 0 is a real value.
    if let Some(ac) = r.arg_count {
        fields.push(("argCount", Json::Num(ac)));
    }
    // Appended LAST, after argCount, and only
    // when the receiver's DECLARED type was generic.
    if let Some(args) = &r.receiver_args {
        fields.push((
            "receiverArgs",
            Json::Arr(args.iter().map(|a| Json::Str(a.clone())).collect()),
        ));
    }
    // Appended LAST of all, after receiverArgs, and only when the ref sits
    // inside a type.
    if !r.outer_types.is_empty() {
        fields.push((
            "outerTypes",
            Json::Arr(r.outer_types.iter().map(|t| Json::Str(t.clone())).collect()),
        ));
    }
    // Appended LAST of all, after outerTypes, and only set for a 'ctor-param'
    // ref whose type was generic.
    if let Some(args) = &r.args {
        fields.push((
            "args",
            Json::Arr(args.iter().map(|a| Json::Str(a.clone())).collect()),
        ));
    }
    // Appended after args, and only for a two-segment chain whose
    // head the enclosing scope could type.
    if let Some(owner) = &r.receiver_property_owner {
        fields.push(("receiverPropertyOwner", Json::Str(owner.clone())));
    }
    // Appended LAST of all, and always as a pair.
    if let Some(owner) = &r.receiver_call_owner {
        fields.push(("receiverCallOwner", Json::Str(owner.clone())));
    }
    if let Some(member) = &r.receiver_call_member {
        fields.push(("receiverCallMember", Json::Str(member.clone())));
    }
    // Appended LAST of all, and only when the member carried a written list.
    if let Some(count) = r.method_type_arg_count {
        fields.push(("methodTypeArgCount", Json::Num(count)));
    }
    // Appended LAST of all, after methodTypeArgCount: one entry per argument
    // position, null where no positional lambda literal sits.
    if let Some(shapes) = &r.lambda_arg_shape {
        let entries = shapes
            .iter()
            .map(|shape| match shape {
                Some(s) => Json::Obj(vec![
                    ("valueOnly", Json::Bool(s.value_only)),
                    ("implicit", Json::Bool(s.implicitly_typed)),
                ]),
                None => Json::Null,
            })
            .collect();
        fields.push(("lambdaArgShape", Json::Arr(entries)));
    }
    if let Some(qualified) = &r.receiver_type_qualified {
        fields.push(("receiverTypeQualified", Json::Str(qualified.clone())));
    }
    if r.unqualified_call {
        fields.push(("unqualifiedCall", Json::Bool(true)));
    }
    if r.unqualified_read {
        fields.push(("unqualifiedRead", Json::Bool(true)));
    }
    if r.read_as_qualifier {
        fields.push(("readAsQualifier", Json::Bool(true)));
    }
    Json::Obj(fields)
}

// Field order (`name`, `kind`, `line`, `owner`) is significant, `owner`
// omitted when empty.
fn name_to_json(n: &NameRecord) -> Json {
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("name", Json::Str(n.name.clone())),
        ("kind", Json::Str(n.kind.clone())),
        ("line", Json::Num(n.line)),
    ];
    if !n.owner.is_empty() {
        fields.push(("owner", Json::Str(n.owner.clone())));
    }
    Json::Obj(fields)
}

// Field order (`verb`, `message`, `namespace`, `line`, `outerTypes`,
// `enclosingMethod`) is significant; `outerTypes` is omitted when empty,
// same as `ref_to_json`'s, and `enclosingMethod` is omitted when absent.
fn publish_to_json(p: &PublishRecord) -> Json {
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("verb", Json::Str(p.verb.clone())),
        ("message", Json::Str(p.message.clone())),
        ("namespace", Json::Str(p.namespace.clone())),
        ("line", Json::Num(p.line)),
    ];
    if !p.outer_types.is_empty() {
        fields.push((
            "outerTypes",
            Json::Arr(p.outer_types.iter().map(|t| Json::Str(t.clone())).collect()),
        ));
    }
    if let Some(method) = &p.enclosing_method {
        fields.push(("enclosingMethod", Json::Str(method.clone())));
    }
    Json::Obj(fields)
}

// Field order (`handler`, `namespace`, `line`) is significant.
fn handler_registration_to_json(r: &HandlerRegistrationRecord) -> Json {
    Json::Obj(vec![
        ("handler", Json::Str(r.handler.clone())),
        ("namespace", Json::Str(r.namespace.clone())),
        ("line", Json::Num(r.line)),
    ])
}

/// Serializes a C# extraction as JSON.
pub fn extraction_to_json(e: &Extraction) -> String {
    let purpose_json = match &e.purpose {
        Some(p) => Json::Str(p.clone()),
        None => Json::Null,
    };
    let mut fields = vec![
        ("purpose", purpose_json),
        ("defs", Json::Arr(e.defs.iter().map(def_to_json).collect())),
        (
            "usings",
            Json::Arr(e.usings.iter().map(using_to_json).collect()),
        ),
        ("refs", Json::Arr(e.refs.iter().map(ref_to_json).collect())),
        (
            "names",
            Json::Arr(e.names.iter().map(name_to_json).collect()),
        ),
        (
            "publishes",
            Json::Arr(e.publishes.iter().map(publish_to_json).collect()),
        ),
        (
            "handlerRegistrations",
            Json::Arr(
                e.handler_registrations
                    .iter()
                    .map(handler_registration_to_json)
                    .collect(),
            ),
        ),
    ];
    // Omitted when empty, so a file that states no transport site dumps
    // exactly as it did before the key existed.
    if !e.transport.is_empty() {
        let sites = serde_json::to_value(&e.transport).unwrap_or_default();
        fields.push(("transport", from_serde(&sites)));
    }
    Json::Obj(fields).to_pretty_string()
}

fn from_serde(value: &serde_json::Value) -> Json {
    match value {
        serde_json::Value::Null => Json::Null,
        serde_json::Value::Bool(b) => Json::Bool(*b),
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(u) => Json::Num(usize::try_from(u).unwrap_or(usize::MAX)),
            None => Json::Int(n.as_i64().unwrap_or_default()),
        },
        serde_json::Value::String(s) => Json::Str(s.clone()),
        serde_json::Value::Array(items) => Json::Arr(items.iter().map(from_serde).collect()),
        serde_json::Value::Object(map) => Json::Map(
            map.iter()
                .map(|(k, v)| (k.clone(), from_serde(v)))
                .collect(),
        ),
    }
}

/// Render a TS/JS file's dump-extract JSON. The reader expects
/// `{purpose, defs, usings, refs, names}`, and a TS fragment carries no
/// `usings` and no `names`, so both keys are dropped -- the dump is a
/// three-key object.
pub fn ts_extraction_to_json(purpose: &Option<String>, fragment: &TsFragment) -> String {
    let purpose_json = match purpose {
        Some(p) => Json::Str(p.clone()),
        None => Json::Null,
    };
    let root = Json::Obj(vec![
        ("purpose", purpose_json),
        (
            "defs",
            Json::Arr(
                fragment
                    .defs
                    .iter()
                    .map(|d| {
                        Json::Obj(vec![
                            ("name", Json::Str(d.name.clone())),
                            ("kind", Json::Str(d.kind.clone())),
                            ("line", Json::Num(d.line)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "refs",
            Json::Arr(
                fragment
                    .refs
                    .iter()
                    .map(|r| {
                        let mut fields = vec![
                            ("kind", Json::Str(r.kind.clone())),
                            ("name", Json::Str(r.name.clone())),
                        ];
                        if let Some(m) = &r.member {
                            fields.push(("member", Json::Str(m.clone())));
                        }
                        fields.push(("line", Json::Num(r.line)));
                        Json::Obj(fields)
                    })
                    .collect(),
            ),
        ),
    ]);
    root.to_pretty_string()
}
