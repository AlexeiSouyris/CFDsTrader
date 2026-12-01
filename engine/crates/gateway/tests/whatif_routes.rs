//! ¿Y si…? (#1041): el impacto de un shock en las posiciones paper, con el riesgo del motor, y su
//! contrato. Números inventados con la forma de los contratos.

use std::path::PathBuf;

use cfds_core::{PaperAccount, Position};
use cfds_gateway::whatif::{ImpactRequest, impact};
use cfds_risk::RiskConfig;
use rust_decimal::Decimal;
use serde_json::{Value, json};

const RISK: &str = include_str!("../../../../config/risk.toml");

fn report() -> Value {
    let target = |id: &str, n: u32, p10: &str, p50: &str, p90: &str| {
        json!({
            "instrument_id": id, "series_id": format!("daily_candles:{id}"),
            "horizons": [{
                "horizon": 1, "n": n, "insufficient": n < 10,
                "percentiles": [
                    {"p": 10, "move_pct": p10}, {"p": 50, "move_pct": p50}, {"p": 90, "move_pct": p90}
                ],
                "positive_pct": "50"
            }]
        })
    };
    json!({
        "config_version": 1, "computed_at": "2026-12-01T12:00:00Z",
        "horizons": [1], "percentiles": [10, 50, 90], "min_episodes": 10, "min_gap_sessions": 10,
        "out_of_sample": [],
        "shocks": [{
            "id": "vix_up_25", "kind": "vix", "direction": "up", "threshold": "25", "unit": "pct",
            "label": "VIX +25 %", "series_id": "vix_daily:VIX", "episodes": [],
            "targets": [target("US100", 16, "-5", "-1", "2"), target("DE40", 6, "-4", "-2", "1")]
        }]
    })
}

fn position(id: &str, inst: &str, side: &str, last: &str, stop: &str) -> Position {
    serde_json::from_value(json!({
        "position_id": id, "order_id": id, "instrument_id": inst, "side": side, "size": "2",
        "entry": last, "stop": stop, "tp1": null, "opened_at": "2026-12-01T10:00:00Z",
        "last": last, "unrealized_pl": "0", "unrealized_r": "0", "margin": "1000",
        "as_of": "2026-12-01T11:00:00Z"
    }))
    .unwrap()
}

fn account() -> PaperAccount {
    serde_json::from_value(json!({
        "mode": "paper", "currency": "EUR", "as_of": "2026-12-01T11:00:00Z",
        "equity": "10000", "unrealized_pl": "0", "realized_pl_today": "0",
        "margin_used": "2000", "margin_free": "8000", "leverage": "1",
        "daily_loss_used_pct": "1", "open_positions": 3, "max_positions": 5,
        "kill_switch": { "active": false }
    }))
    .unwrap()
}

fn validator(name: &str) -> jsonschema::Validator {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts")
        .join(name);
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}

#[test]
fn impact_runs_positions_through_risk_and_matches_contract() {
    let risk = RiskConfig::from_toml(RISK).unwrap();
    let positions = vec![
        // Largo US100 a 20000, stop a 19500 (−2,5 %): el p10 (−5 %) lo cruza.
        position("p1", "US100", "long", "20000", "19500"),
        // Corto DE40 a 18000, stop a 18500: el p10 (−4 %) gana.
        position("p2", "DE40", "short", "18000", "18500"),
        // Sin reacción en el informe: no suma y lo dice.
        position("p3", "US30", "long", "40000", "39000"),
    ];
    let req = ImpactRequest {
        shock_id: "vix_up_25".into(),
        horizon: 1,
    };
    let out = impact(&report(), &req, &positions, &account(), &risk).unwrap();
    let us = &out.positions[0];
    assert_eq!(us.stop_distance_pct, Decimal::new(25, 1));
    assert_eq!(us.n, Some(16));
    let p10 = &us.scenarios[0];
    assert_eq!(p10.price, Decimal::from(19000));
    assert_eq!(p10.pl_change, Decimal::from(-2000));
    assert!(p10.stop_crossed);
    assert_eq!(p10.pl_change_at_stop, Some(Decimal::from(-1000)));
    assert_eq!(p10.margin, Decimal::from(950));
    let de = &out.positions[1];
    assert!(de.insufficient);
    assert_eq!(de.scenarios[0].pl_change, Decimal::from(1440));
    assert!(!de.scenarios[0].stop_crossed);
    let none = &out.positions[2];
    assert_eq!(
        (none.n, none.insufficient, none.scenarios.len()),
        (None, true, 0)
    );
    // p10: −2000 + 1440 = −560 (5,6 % de pérdida sumada al 1 % usado; el tope es el de risk.toml).
    let t10 = &out.totals[0];
    assert_eq!(t10.pl_change, Decimal::from(-560));
    assert_eq!(t10.pl_change_with_stops, Decimal::from(440));
    assert_eq!(t10.daily_loss_after_pct, Decimal::new(66, 1));
    assert_eq!(
        t10.breaches_daily_loss,
        Decimal::new(66, 1) > risk.max_daily_loss_pct
    );
    let doc = serde_json::to_value(&out).unwrap();
    let errors: Vec<String> = validator("whatif_impact.v1.schema.json")
        .iter_errors(&doc)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let report_errors: Vec<String> = validator("whatif_report.v1.schema.json")
        .iter_errors(&report())
        .map(|e| e.to_string())
        .collect();
    assert!(report_errors.is_empty(), "{report_errors:?}");
}

#[test]
fn unknown_shock_or_horizon_is_rejected() {
    let risk = RiskConfig::from_toml(RISK).unwrap();
    for (shock, horizon) in [("nada", 1), ("vix_up_25", 5)] {
        let req = ImpactRequest {
            shock_id: shock.into(),
            horizon,
        };
        assert!(impact(&report(), &req, &[], &account(), &risk).is_err());
    }
}
