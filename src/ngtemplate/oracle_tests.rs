use super::scope::analyze;
use std::fs;

#[test]
#[ignore = "writes the development trace only on an explicit corpus-check request"]
fn angular_scope_current_trace() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(std::env::var("ANGULAR_SCOPE_INPUT").unwrap()).unwrap())
            .unwrap();
    let rows: Vec<_> = cases.iter().map(|case| serde_json::json!({"id": case["id"], "buildIdentity": option_env!("FRAGMENT_BUILD_IDENTITY").unwrap_or("mutation-harness"), "analysis": analyze(case["template"].as_str().unwrap(), 1)})).collect();
    fs::write(
        std::env::var("ANGULAR_SCOPE_OUTPUT").unwrap(),
        serde_json::to_vec_pretty(&rows).unwrap(),
    )
    .unwrap();
}
