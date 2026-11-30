//! Interactivos de las lecciones (#925): los cálculos de ejemplo cumplen su contrato y dan las
//! cuentas del texto de la lección.

mod common;

use cfds_academy::replay::{BarStore, OrderSide};
use cfds_academy::widgets::{
    CandleSpreadRequest, PositionPnlRequest, WidgetError, candle_spread, position_pnl,
};
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_market_data::{SplitConfig, plan};
use chrono::{DateTime, Datelike, Utc, Weekday};
use common::{assert_valid, def_validator};
use rust_decimal::Decimal;
use rust_decimal::dec;
use serde_json::json;

const SPLIT: &str = include_str!("../../../../config/data_split.toml");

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

/// Velas de 15 m de lunes a viernes entre `first` y `last`; `flat` = velas que no se mueven.
struct Synthetic {
    first: DateTime<Utc>,
    last: DateTime<Utc>,
    flat: bool,
}

fn synthetic() -> Synthetic {
    Synthetic {
        first: "2015-01-05T00:00:00Z".parse().unwrap(),
        last: "2020-12-31T23:45:00Z".parse().unwrap(),
        flat: false,
    }
}

impl BarStore for Synthetic {
    async fn range(
        &self,
        _: &InstrumentId,
        _: Timeframe,
    ) -> Result<Option<(DateTime<Utc>, DateTime<Utc>)>, String> {
        Ok(Some((self.first, self.last)))
    }

    async fn bars(
        &self,
        id: &InstrumentId,
        tf: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        let mut out = Vec::new();
        let mut t = from.max(self.first);
        while t < to && t <= self.last {
            if !matches!(t.weekday(), Weekday::Sat | Weekday::Sun) {
                let open = Decimal::from(6000 + t.timestamp() / 900 % 41);
                let (up, down) = if self.flat {
                    (dec!(0), dec!(0))
                } else {
                    (dec!(3), dec!(1.5))
                };
                out.push(Candle {
                    instrument_id: id.clone(),
                    timeframe: tf,
                    start: t,
                    open,
                    high: open + up,
                    low: open - down,
                    close: open + up / dec!(2),
                    volume: None,
                });
            }
            t += tf.duration();
        }
        Ok(out)
    }
}

fn spread_req(stop: Option<Decimal>) -> CandleSpreadRequest {
    CandleSpreadRequest {
        instrument_id: None,
        seed: None,
        stop_points: stop,
    }
}

fn ids() -> Vec<InstrumentId> {
    ["US500", "US100"]
        .map(|s| InstrumentId::try_from(s.to_owned()).unwrap())
        .to_vec()
}

fn split() -> SplitConfig {
    SplitConfig::from_toml(SPLIT).unwrap()
}

#[tokio::test]
async fn candle_spread_puts_the_catalog_spread_next_to_a_research_candle() {
    let store = synthetic();
    let oos = plan(store.first, store.last, &split())
        .unwrap()
        .out_of_sample
        .start;
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40u64 {
        let r = candle_spread(
            &store,
            &split(),
            &ids(),
            dec!(0.9),
            &spread_req(Some(dec!(4))),
            seed,
            20,
        )
        .await
        .unwrap();
        // nunca toca el fuera de muestra
        assert!(
            r.candle.start + chrono::TimeDelta::minutes(15) <= oos,
            "{}",
            r.candle.start
        );
        assert_eq!(r.range_points, dec!(4.5));
        assert_eq!(r.spread_pct_of_range, Some(dec!(20)));
        // 0,9 / 4 = 0,225 → 0,23 (a 2 decimales, mitad hacia arriba)
        assert_eq!(r.spread_r, Some(dec!(0.23)));
        assert_eq!(r.seed, seed.to_string());
        seen.insert(r.candle.start);
        let doc = serde_json::to_value(&r).unwrap();
        assert_valid("academy_candle_spread.v1.schema.json", &doc);
    }
    assert!(seen.len() > 30, "la semilla cambia la vela");
    // misma semilla, misma vela
    let a = candle_spread(
        &store,
        &split(),
        &ids(),
        dec!(0.9),
        &spread_req(None),
        7,
        20,
    )
    .await
    .unwrap();
    let b = candle_spread(
        &store,
        &split(),
        &ids(),
        dec!(0.9),
        &spread_req(None),
        7,
        20,
    )
    .await
    .unwrap();
    assert_eq!(a, b);
    assert_eq!(a.spread_r, None);
}

#[tokio::test]
async fn candle_spread_without_movement_or_data_says_so() {
    let flat = Synthetic {
        flat: true,
        ..synthetic()
    };
    let r = candle_spread(&flat, &split(), &ids(), dec!(0.9), &spread_req(None), 1, 20)
        .await
        .unwrap();
    assert_eq!((r.range_points, r.spread_pct_of_range), (dec!(0), None));
    assert_valid(
        "academy_candle_spread.v1.schema.json",
        &serde_json::to_value(&r).unwrap(),
    );

    // menos datos que el fuera de muestra: no hay período de investigación
    let short = Synthetic {
        first: "2020-06-01T00:00:00Z".parse().unwrap(),
        ..synthetic()
    };
    let e = candle_spread(
        &short,
        &split(),
        &ids(),
        dec!(0.9),
        &spread_req(None),
        1,
        20,
    )
    .await;
    assert!(matches!(e, Err(WidgetError::NoData(_))), "{e:?}");

    let mut other = spread_req(None);
    other.instrument_id = Some(InstrumentId::try_from("DE40".to_owned()).unwrap());
    let e = candle_spread(&synthetic(), &split(), &ids(), dec!(0.9), &other, 1, 20).await;
    assert!(matches!(e, Err(WidgetError::Invalid(_))), "{e:?}");
    for (spread, stop) in [(dec!(0), None), (dec!(0.9), Some(dec!(0)))] {
        let e = candle_spread(
            &synthetic(),
            &split(),
            &ids(),
            spread,
            &spread_req(stop),
            1,
            20,
        )
        .await;
        assert!(matches!(e, Err(WidgetError::Invalid(_))), "{e:?}");
    }
}

#[test]
fn candle_spread_request_follows_its_contract() {
    let v = def_validator("academy_candle_spread.v1.schema.json", "request");
    for ok in [
        json!({"instrument_id": "US500"}),
        json!({}),
        json!({"instrument_id": "US100", "seed": "123", "stop_points": "4.5"}),
        json!({"instrument_id": "US30", "seed": null, "stop_points": null}),
    ] {
        assert!(v.is_valid(&ok), "{ok}");
        serde_json::from_value::<CandleSpreadRequest>(ok).unwrap();
    }
    for bad in [
        json!({"instrument_id": "us500"}),
        json!({"instrument_id": "US500", "stop_points": 4}),
        json!({"instrument_id": "US500", "x": 1}),
    ] {
        assert!(!v.is_valid(&bad), "{bad}");
        assert!(serde_json::from_value::<CandleSpreadRequest>(bad).is_err());
    }
}
