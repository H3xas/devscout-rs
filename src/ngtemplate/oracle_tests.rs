use super::scope::analyze;
use std::fs;

pub(super) fn boundaries(text: &str) -> Vec<serde_json::Value> {
    let mut spans = Vec::new();
    let mut record = |expr: &str, start: usize| {
        let start = start + expr.len() - expr.trim_start().len();
        let end = start + expr.trim().len();
        spans.push(serde_json::json!({"start": start, "end": end}));
    };
    for event in super::markup::events(text, 1) {
        match event {
            super::markup::Event::Interp { expr, start, .. } => record(&expr, start),
            super::markup::Event::Open { attrs, .. } => {
                for attr in attrs {
                    if let Some((value, line)) = attr.value {
                        for expr in super::markup::interpolations(&value, line)
                            .into_iter()
                            .flatten()
                        {
                            record(&expr.text, attr.value_start + expr.start);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    spans
}

#[test]
fn angular_boundary_observation_retains_valid_byte_ranges() {
    let text = "π😀 <p title=\"{{ x }}\">{{   }}</p>";
    let spans = boundaries(text);
    assert_eq!(spans.len(), 2);
    let payloads: Vec<_> = spans
        .iter()
        .map(|span| {
            let start = span["start"].as_u64().unwrap() as usize;
            let end = span["end"].as_u64().unwrap() as usize;
            &text[start..end]
        })
        .collect();
    assert_eq!(payloads, ["x", ""]);
}

#[test]
#[ignore = "writes the development trace only on an explicit corpus-check request"]
fn angular_scope_current_trace() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(std::env::var("ANGULAR_SCOPE_INPUT").unwrap()).unwrap())
            .unwrap();
    let rows: Vec<_> = cases.iter().map(|case| {
        let text = case["template"].as_str().unwrap();
        let literal = serde_json::to_string(text).unwrap();
        let raw = &literal[1..literal.len() - 1];
        let origin = super::origin::Inline::new(raw, 18, 1).expect("supported corpus literal");
        let inline_spans: Vec<_> = boundaries(&origin.text).into_iter().map(|s| {
            serde_json::json!({"start": origin.offset(s["start"].as_u64().unwrap() as usize), "end": origin.offset(s["end"].as_u64().unwrap() as usize)})
        }).collect();
        let source_inline = case.get("sourceOrigin").filter(|v| !v.is_null()).map(|source| {
            let origin = super::origin::Inline::new(source["raw"].as_str().unwrap(), source["start"].as_u64().unwrap() as usize, source["firstLine"].as_u64().unwrap() as usize).expect("supported source literal");
            assert_eq!(origin.text, text);
            let spans: Vec<_> = boundaries(text).into_iter().map(|s| serde_json::json!({"start": origin.offset(s["start"].as_u64().unwrap() as usize), "end": origin.offset(s["end"].as_u64().unwrap() as usize)})).collect();
            serde_json::json!({"origin": source, "analysis": origin.analyze(), "interpolations": spans})
        });
        serde_json::json!({"sourceInline": source_inline, "inline": {"source": format!("const template = {literal};"), "analysis": origin.analyze(), "interpolations": inline_spans}, "id": case["id"], "buildIdentity": option_env!("FRAGMENT_BUILD_IDENTITY").unwrap_or("mutation-harness"), "analysis": analyze(text, 1), "interpolations": boundaries(text)})
    }).collect();
    fs::write(
        std::env::var("ANGULAR_SCOPE_OUTPUT").unwrap(),
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}
