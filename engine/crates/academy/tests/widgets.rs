//! Interactivos de las lecciones (#925): los cálculos de ejemplo cumplen su contrato y dan las
//! cuentas del texto de la lección.

mod common;

use cfds_academy::replay::OrderSide;
use cfds_academy::widgets::{PositionPnlRequest, WidgetError, position_pnl};
use common::{assert_valid, def_validator};
use rust_decimal::Decimal;
use rust_decimal::dec;
use serde_json::json;

fn pnl(side: OrderSide, size: Decimal, entry: Decimal, exit: Decimal) -> PositionPnlRequest {
    PositionPnlRequest {
        side,
        size,
        entry,
        exit,
    }
}

#[test]
fn position_pnl_gives_the_worked_examples_of_lesson_1_2() {
    // la tabla «Ejemplo resuelto» de docs/academia/nivel-01-2-largo-y-corto.md
    let cases = [
        (
            OrderSide::Long,
            dec!(2),
            dec!(6000),
            dec!(6025),
            dec!(25),
            dec!(50),
        ),
        (
            OrderSide::Short,
            dec!(1),
            dec!(25000),
            dec!(25040),
            dec!(-40),
            dec!(-40),
        ),
        (
            OrderSide::Short,
            dec!(3),
            dec!(24000),
            dec!(23950),
            dec!(50),
            dec!(150),
        ),
        // «Probá antes de seguir»: un corto y el precio sube 30 puntos
        (
            OrderSide::Short,
            dec!(1),
            dec!(6000),
            dec!(6030),
            dec!(-30),
            dec!(-30),
        ),
    ];
    for (side, size, entry, exit, points, result) in cases {
        let r = position_pnl(&pnl(side, size, entry, exit)).unwrap();
        assert_eq!(
            (r.points, r.result),
            (points, result),
            "{side:?} {entry}→{exit}"
        );
    }
}

#[test]
fn position_pnl_long_to_zero_loses_entry_times_size() {
    let r = position_pnl(&pnl(OrderSide::Long, dec!(0.5), dec!(100.5), dec!(0))).unwrap();
    assert_eq!(r.result, dec!(-50.25));
}

#[test]
fn position_pnl_flat_is_zero_without_sign() {
    for side in [OrderSide::Long, OrderSide::Short] {
        let r = position_pnl(&pnl(side, dec!(2), dec!(6000), dec!(6000.0))).unwrap();
        assert_eq!(serde_json::to_value(&r).unwrap()["result"], json!("0"));
    }
}

#[test]
fn position_pnl_rejects_bad_requests() {
    let bad = [
        pnl(OrderSide::Long, dec!(0), dec!(6000), dec!(6010)),
        pnl(OrderSide::Long, dec!(1), dec!(0), dec!(6010)),
        pnl(OrderSide::Short, dec!(1), dec!(6000), dec!(-1)),
    ];
    for req in bad {
        assert!(matches!(position_pnl(&req), Err(WidgetError::Invalid(_))));
    }
    let huge = pnl(OrderSide::Long, Decimal::MAX, dec!(1), Decimal::MAX);
    assert!(position_pnl(&huge).is_err());
}

#[test]
fn position_pnl_follows_its_contract() {
    let req = pnl(OrderSide::Short, dec!(1), dec!(25000), dec!(25040.5));
    let body = serde_json::to_value(&req).unwrap();
    assert!(def_validator("academy_position_pnl.v1.schema.json", "request").is_valid(&body));
    let back: PositionPnlRequest = serde_json::from_value(body).unwrap();
    assert_eq!(back, req);
    let doc = serde_json::to_value(position_pnl(&req).unwrap()).unwrap();
    assert_valid("academy_position_pnl.v1.schema.json", &doc);
    assert_eq!(doc["points"], json!("-40.5"));
    // un número en vez de string, o un campo de más, no pasa
    let wrong = json!({ "side": "long", "size": 1, "entry": "1", "exit": "2" });
    assert!(serde_json::from_value::<PositionPnlRequest>(wrong).is_err());
    let extra = json!({ "side": "long", "size": "1", "entry": "1", "exit": "2", "x": 1 });
    assert!(serde_json::from_value::<PositionPnlRequest>(extra).is_err());
}
