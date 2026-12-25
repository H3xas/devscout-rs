//! The original scanner projection retained alongside the compiler occurrence trace.

use devscout_rs::ngtemplate::scan_template;
use std::{fs, path::Path};

#[test]
#[ignore = "writes a measurement only when explicitly requested by the corpus checker"]
fn angular_scope_original_projection() {
    let input = std::env::var("ANGULAR_SCOPE_INPUT").unwrap();
    let output = std::env::var("ANGULAR_SCOPE_OUTPUT").unwrap();
    let cases: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
    let rows: Vec<_> = cases
        .iter()
        .map(|case| {
            serde_json::json!({
                "id": case["id"],
                "scan": scan_template(case["template"].as_str().unwrap(), 1),
                "identity": "unrepresented",
            })
        })
        .collect();
    fs::write(
        Path::new(&output),
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}
