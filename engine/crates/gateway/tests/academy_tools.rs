//! Las respuestas de `/api/v1/academy/tools/*` cumplen sus contratos (#925).

use std::path::PathBuf;

use cfds_gateway::academy_widgets::respond_academy_tools;
use cfds_risk::RiskConfig;
use serde_json::Value;

const RISK: &str = include_str!("../../../../config/risk.toml");

fn validate(contract: &str, body: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts")
        .join(contract);
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let doc: Value = serde_json::from_str(body).unwrap();
    let errors: Vec<String> = v.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{contract}: {errors:?}");
}

#[test]
fn responses_match_contracts() {
    let cfg = RiskConfig::from_toml(RISK).unwrap();
    for q in ["size=3&stop=20&points=50", "size=2&stop=40&money=-30.5"] {
        let r = respond_academy_tools(&cfg, "GET", "/api/v1/academy/tools/r", Some(q));
        assert_eq!(r.status, 200);
        validate("academy_tool_r.v1.schema.json", &r.body);
    }
    for q in ["equity=10000", "equity=12345.67"] {
        let r = respond_academy_tools(&cfg, "GET", "/api/v1/academy/tools/streak", Some(q));
        assert_eq!(r.status, 200);
        validate("academy_tool_streak.v1.schema.json", &r.body);
    }
}
