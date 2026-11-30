//! Costos previstos del ticket (#922, `ticket_costs.v1`): mismo cálculo que el backtest
//! (`round_trip_estimate`), con el último cierre y el tipo vigente del broker. Datos sintéticos.

use std::collections::BTreeMap;

use cfds_backtest::{
    AccountFx, Commission, CostConfig, DailyRates, ExitConfig, FundingRates, InstrumentCosts,
    round_trip_estimate,
};
use cfds_broker::{BrokerConfig, CostEstimateError, FundingSetup, MarketSetup, PaperBroker};
use cfds_core::{Candle, InstrumentId, OrderSide, ReferenceRate, Timeframe};
use cfds_risk::{InstrumentLimits, RiskConfig};
use cfds_strategy::Side;
use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};

const RISK: &str = include_str!("../../risk/tests/neutral_risk.toml");
const BACKTEST: &str = include_str!("../../../../config/backtest.toml");
const BROKER: &str = include_str!("fixtures/broker.toml");

fn t(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn id() -> InstrumentId {
    "US100".parse().unwrap()
}

fn cost_cfg() -> CostConfig {
    CostConfig {
        slippage_spread_fraction: dec!(0.1),
        slippage_ticks: dec!(1),
    }
}

fn costs() -> InstrumentCosts {
    InstrumentCosts {
        spread: dec!(1),
        tick: dec!(0.1),
        commission: Commission::None,
        funding_admin_fee_pct: dec!(2.5),
        funding_day_count: dec!(365),
    }
}

/// Cuatro velas de 15m desde el 18-11-2026 09:00 UTC: cierres 100, 101, 102 y 103.
fn candles() -> Vec<Candle> {
    (0..4)
        .map(|i| {
            let c = dec!(100) + Decimal::from(i);
            Candle {
                instrument_id: id(),
                timeframe: Timeframe::M15,
                start: t("2026-11-18T09:00:00Z") + TimeDelta::minutes(15 * i),
                open: c,
                high: c + dec!(1),
                low: c - dec!(1),
                close: c,
                volume: None,
            }
        })
        .collect()
}

fn broker(rates: FundingRates, fx: AccountFx) -> PaperBroker {
    let cfg = BrokerConfig::from_toml(
        BROKER,
        RiskConfig::from_toml(RISK).unwrap(),
        cost_cfg(),
        ExitConfig::from_toml(BACKTEST).unwrap(),
        chrono_tz::Europe::Madrid,
    )
    .unwrap();
    let market = MarketSetup {
        limits: InstrumentLimits {
            max_leverage: dec!(10),
            margin_pct: dec!(5),
            min_deal_size: Some(dec!(0.01)),
        },
        costs: costs(),
        account_to_instrument: fx,
        candles: candles(),
        funding: FundingSetup {
            cutoff: NaiveTime::from_hms_opt(23, 0, 0).unwrap(),
            tz: chrono_tz::Europe::Madrid,
            rates,
        },
    };
    PaperBroker::new(
        cfg,
        [(id(), market)].into_iter().collect::<BTreeMap<_, _>>(),
    )
}

#[test]
fn uses_the_last_closed_candle_and_the_backtest_formula() {
    let b = broker(FundingRates::Constant(dec!(2)), AccountFx::Same);
    // 09:40: cerraron las velas de 09:00 y 09:15 (la de 09:30 no): referencia 101.
    let c = b
        .cost_estimate(
            &id(),
            OrderSide::Long,
            dec!(5),
            2,
            None,
            t("2026-11-18T09:40:00Z"),
        )
        .unwrap();
    assert_eq!(c.reference, dec!(101));
    assert!(!c.price_given);
    assert_eq!(c.as_of, t("2026-11-18T09:30:00Z"));
    let e = round_trip_estimate(
        Side::Long,
        dec!(101),
        dec!(5),
        2,
        dec!(2),
        &costs(),
        &cost_cfg(),
    );
    assert_eq!(c.spread, e.spread);
    assert_eq!(c.slippage, e.slippage);
    assert_eq!(c.total, e.total.round_dp(2));
    // spread 1 × 5 = 5; slippage 2 × 0,2 × 5 = 2; financiación 2 × 101 × 5 × 4,5 % / 365.
    assert_eq!(c.spread, dec!(5));
    assert_eq!(c.slippage, dec!(2));
    assert_eq!(c.funding, dec!(0.12));
    assert_eq!(c.total_account, Some(c.total));
    assert!(c.total > Decimal::ZERO);
}

#[test]
fn a_given_price_replaces_the_last_close() {
    let b = broker(FundingRates::Constant(dec!(2)), AccountFx::Same);
    let now = t("2026-11-18T12:00:00Z");
    let c = b
        .cost_estimate(&id(), OrderSide::Short, dec!(1), 0, Some(dec!(20000)), now)
        .unwrap();
    assert_eq!(c.reference, dec!(20000));
    assert!(c.price_given);
    assert_eq!(c.as_of, now);
    assert_eq!(c.funding, dec!(0));
    assert_eq!(c.total, dec!(1.4));
}

#[test]
fn missing_data_is_an_error_never_a_zero() {
    let b = broker(FundingRates::Constant(dec!(2)), AccountFx::Same);
    let before = t("2026-11-18T08:00:00Z");
    assert_eq!(
        b.cost_estimate(&id(), OrderSide::Long, dec!(1), 0, None, before),
        Err(CostEstimateError::NoPrice)
    );
    assert_eq!(
        b.cost_estimate(
            &"DE40".parse().unwrap(),
            OrderSide::Long,
            dec!(1),
            0,
            None,
            before
        ),
        Err(CostEstimateError::UnknownInstrument)
    );
    for (size, price) in [(dec!(0), None), (dec!(-1), None), (dec!(1), Some(dec!(0)))] {
        assert_eq!(
            b.cost_estimate(&id(), OrderSide::Long, size, 0, price, before),
            Err(CostEstimateError::InvalidInput)
        );
    }
    // Serie de €STR publicada recién el 19-11: el 18-11 no hay tasa.
    let rates = DailyRates::new(vec![ReferenceRate {
        series: "ESTR".into(),
        ref_date: "2026-11-18".parse().unwrap(),
        published_at: t("2026-11-19T08:00:00Z"),
        rate_pct: dec!(2),
    }])
    .unwrap();
    let b = broker(FundingRates::Daily(rates), AccountFx::Same);
    assert_eq!(
        b.cost_estimate(
            &id(),
            OrderSide::Long,
            dec!(1),
            1,
            None,
            t("2026-11-18T12:00:00Z")
        ),
        Err(CostEstimateError::NoFundingRate)
    );
}

#[test]
fn without_fx_rate_the_account_total_is_null() {
    let b = broker(
        FundingRates::Constant(dec!(2)),
        AccountFx::Missing {
            pair: "EURUSD".into(),
        },
    );
    let c = b
        .cost_estimate(
            &id(),
            OrderSide::Long,
            dec!(1),
            0,
            None,
            t("2026-11-18T12:00:00Z"),
        )
        .unwrap();
    assert_eq!(c.total_account, None);
    assert!(c.total > Decimal::ZERO);
}

#[test]
fn serializes_to_the_contract_with_signed_funding() {
    let b = broker(FundingRates::Constant(dec!(6)), AccountFx::Same);
    let c = b
        .cost_estimate(
            &id(),
            OrderSide::Short,
            dec!(100),
            30,
            Some(dec!(100)),
            t("2026-11-18T12:00:00Z"),
        )
        .unwrap();
    assert!(c.funding < Decimal::ZERO, "{c:?}");
    let json = serde_json::to_value(&c).unwrap();
    assert!(json["funding"].as_str().unwrap().starts_with('-'));
    assert_eq!(json["side"], "short");
    let back: cfds_core::TicketCosts = serde_json::from_value(json).unwrap();
    assert_eq!(back, c);
}
