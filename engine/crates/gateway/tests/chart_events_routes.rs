//! `GET /api/v1/chart/events` (#1034): la línea de tiempo del gráfico. Cada evento en su hora
//! de publicación, nada posterior a "ahora" y la respuesta validada con el contrato. Datos
//! sintéticos: la fuente falsa devuelve también filas del futuro, que no tienen que salir.

use std::path::PathBuf;

use cfds_core::{
    AssetClass, CalendarEstimate, Currency, EconomicEvent, Instrument, InstrumentId, ReleaseActual,
    StatsTimeframe,
};
use cfds_gateway::chart_events::{
    ChartEventsConfig, ChartEventsSource, ClosedBar, Inputs, assemble, is_chart_events_route,
    respond_chart_events,
};
use cfds_market_data::CandleSource;
use cfds_storage::{
    EiaReleaseRow, GdeltBatchCount, NewsItemRow, OfficialReleaseRow, TradingViewAlert,
};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const SURPRISE: &str = include_str!("../../../../config/calendar_surprise.toml");
const NOW: &str = "2026-11-27T16:00:00Z";

fn t(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn cfg() -> ChartEventsConfig {
    ChartEventsConfig::from_toml(GATEWAY, SURPRISE).unwrap()
}

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

struct Local;

impl jsonschema::Retrieve for Local {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let name = uri.as_str().rsplit('/').next().ok_or("uri sin archivo")?;
        let text = std::fs::read_to_string(contracts().join(name))?;
        Ok(serde_json::from_str(&text)?)
    }
}

fn assert_valid(doc: &Value) {
    let name = "gateway_chart_events.v1.schema.json";
    let text = std::fs::read_to_string(contracts().join(name)).unwrap();
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&serde_json::from_str(&text).unwrap())
        .unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "no valida contra {name}: {errors:?}\n{doc}"
    );
}

fn event(name: &str, impact: &str, scheduled: &str, published: &str) -> EconomicEvent {
    serde_json::from_value(json!({
        "source": "forex_factory", "event": name, "country": "US", "instrument_id": null,
        "impact": impact, "scheduled_at": scheduled, "published_at": published
    }))
    .unwrap()
}

fn estimate(forecast: &str, seen: &str) -> CalendarEstimate {
    serde_json::from_value(json!({
        "source": "forex_factory", "event": "CPI m/m", "country": "US",
        "scheduled_at": "2026-11-27T13:30:00Z",
        "forecast_raw": format!("{forecast}%"), "previous_raw": "0.2%",
        "forecast_value": forecast, "previous_value": "0.2", "unit": "percent", "seen_at": seen
    }))
    .unwrap()
}

fn actual(period: &str, value: &str, released: &str, retrieved: &str) -> ReleaseActual {
    serde_json::from_value(json!({
        "source": "bls", "series_id": "CUSR0000SA0", "reference_period": period,
        "value": value, "unit": "level", "vintage": "first",
        "released_at": released, "retrieved_at": retrieved,
        "source_url": "https://api.bls.gov/publicAPI/v1/timeseries/data/CUSR0000SA0"
    }))
    .unwrap()
}

fn fomc(period: &str, status: &str, scheduled: &str, published: &str) -> OfficialReleaseRow {
    OfficialReleaseRow {
        source: "fed_fomc".into(),
        series: "fomc_statement".into(),
        reference_period: period.into(),
        status: status.into(),
        scheduled_at: Some(t(scheduled)),
        published_at: t(published),
        time_rule: "release_page".into(),
        with_press_conference: Some(true),
        source_url: "https://www.federalreserve.gov/x.htm".into(),
    }
}

fn eia(status: &str, scheduled: &str, published: &str) -> EiaReleaseRow {
    EiaReleaseRow {
        report: "wpsr".into(),
        period_end: "2026-11-20".parse().unwrap(),
        status: status.into(),
        scheduled_at: t(scheduled),
        published_at: t(published),
        time_rule: "schedule_standard".into(),
        source_url: "https://www.eia.gov/petroleum/supply/weekly/".into(),
    }
}

fn gdelt(batch: &str, available: &str, events: i64) -> GdeltBatchCount {
    GdeltBatchCount {
        batch_at: t(batch),
        available_at: t(available),
        events,
        material_conflict: events / 2,
        top_root_code: "19".into(),
    }
}

fn news(source: &str, feed: &str, id: &str, published: &str) -> NewsItemRow {
    NewsItemRow {
        source: source.into(),
        feed: feed.into(),
        item_id: id.into(),
        title: format!("Titular {id}"),
        url: format!("https://www.federalreserve.gov/{id}"),
        published_at: t(published),
        retrieved_at: t(published) + TimeDelta::minutes(3),
    }
}

fn alert(seq: i64, received: &str) -> TradingViewAlert {
    TradingViewAlert {
        seq,
        received_at: t(received),
        ticker: Some("US500".into()),
        exchange: None,
        interval: Some("15".into()),
        price: Some("6012.5".parse().unwrap()),
        alert_time: None,
        message: format!("Cruce {seq}"),
    }
}

/// Velas de 15 min con cierre de 12:00 a 16:15: la de las 16:15 todavía no cerró a las 16:00.
fn bars() -> Vec<ClosedBar> {
    let mut out = Vec::new();
    let mut end = t("2026-11-27T12:00:00Z");
    let mut close = rust_decimal::Decimal::from(6000);
    while end <= t("2026-11-27T16:15:00Z") {
        out.push(ClosedBar { end, close });
        end += TimeDelta::minutes(15);
        close += rust_decimal::Decimal::ONE;
    }
    out
}

fn inputs() -> Inputs {
    Inputs {
        official: vec![
            fomc(
                "2026-11-26",
                "scheduled",
                "2026-11-26T19:00:00Z",
                "2026-06-01T00:00:00Z",
            ),
            // la próxima reunión: todavía no se anunció
            fomc(
                "2026-12-10",
                "scheduled",
                "2026-12-10T19:00:00Z",
                "2026-06-01T00:00:00Z",
            ),
        ],
        economic: vec![
            event(
                "CPI m/m",
                "high",
                "2026-11-27T13:30:00Z",
                "2026-11-20T10:00:00Z",
            ),
            // el mismo evento visto otra vez: una sola marca
            event(
                "CPI m/m",
                "high",
                "2026-11-27T13:30:00Z",
                "2026-11-24T10:00:00Z",
            ),
            event(
                "Algo menor",
                "medium",
                "2026-11-27T14:00:00Z",
                "2026-11-20T10:00:00Z",
            ),
            // visto después de su hora: sale cuando se vio
            event(
                "Visto tarde",
                "high",
                "2026-11-27T10:00:00Z",
                "2026-11-27T12:00:00Z",
            ),
            // en el calendario pero todavía no pasó
            event(
                "Futuro",
                "high",
                "2026-11-28T13:30:00Z",
                "2026-11-20T10:00:00Z",
            ),
        ],
        estimates: vec![
            estimate("0.3", "2026-11-26T08:00:00Z"),
            // vista a la hora del dato o después: no es el consenso
            estimate("0.9", "2026-11-27T13:30:00Z"),
        ],
        actuals: vec![
            actual(
                "2026-09",
                "319.04",
                "2026-10-15T12:30:00Z",
                "2026-10-15T12:35:00Z",
            ),
            actual(
                "2026-10",
                "320",
                "2026-11-27T13:30:00Z",
                "2026-11-27T13:31:00Z",
            ),
        ],
        eia: vec![
            eia("scheduled", "2026-11-25T15:30:00Z", "2026-11-10T00:00:00Z"),
            // reprogramada: vale la hora nueva
            eia(
                "rescheduled",
                "2026-11-26T16:00:00Z",
                "2026-11-24T00:00:00Z",
            ),
        ],
        gdelt: vec![
            gdelt("2026-11-27T14:00:00Z", "2026-11-27T14:05:00Z", 55),
            gdelt("2026-11-27T14:15:00Z", "2026-11-27T14:20:00Z", 5),
            gdelt("2026-11-27T15:45:00Z", "2026-11-27T16:05:00Z", 80),
        ],
        news: vec![
            news("fed", "press_monetary", "a", "2026-11-27T14:00:00Z"),
            news("fed", "speeches", "b", "2026-11-27T14:30:00Z"),
            news("fed", "press_monetary", "c", "2026-11-27T17:00:00Z"),
        ],
        alerts: vec![
            alert(7, "2026-11-27T15:00:00Z"),
            alert(8, "2026-11-27T16:30:00Z"),
        ],
        bars: bars(),
    }
}

struct Fake;

impl ChartEventsSource for Fake {
    async fn inputs(
        &self,
        _: &ChartEventsConfig,
        _: &InstrumentId,
        _: CandleSource,
        _: StatsTimeframe,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
    ) -> Result<Inputs, String> {
        Ok(inputs())
    }
}

fn catalog() -> Vec<Instrument> {
    vec![Instrument {
        id: "US500".parse().unwrap(),
        name: "US 500".into(),
        asset_class: AssetClass::Index,
        currency: Currency::USD,
        exchange_timezone: "America/New_York".into(),
    }]
}

async fn get(method: &str, q: &str) -> (u16, String) {
    let r = respond_chart_events(
        &Fake,
        &cfg(),
        &catalog(),
        method,
        "/api/v1/chart/events",
        Some(q),
        t(NOW),
    )
    .await;
    (r.status, r.body)
}

const Q: &str = "instrument=US500&timeframe=15m&from=2026-11-20T00:00:00Z";

#[tokio::test]
async fn every_event_sits_at_its_publication_time_and_never_after_now() {
    let (status, body) = get("GET", Q).await;
    assert_eq!(status, 200, "{body}");
    let doc: Value = serde_json::from_str(&body).unwrap();
    assert_valid(&doc);
    assert_eq!(doc["to"], NOW, "sin ?to, hasta ahora");
    let events = doc["events"].as_array().unwrap();
    let ids: Vec<&str> = events.iter().map(|e| e["id"].as_str().unwrap()).collect();
    for e in events {
        assert!(t(e["available_at"].as_str().unwrap()) <= t(NOW), "{e}");
    }
    let at = |id: &str| {
        events
            .iter()
            .find(|e| e["id"].as_str().unwrap().starts_with(id))
            .unwrap_or_else(|| panic!("falta {id}: {ids:?}"))["available_at"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(at("fomc_statement:2026-11-26"), "2026-11-26T19:00:00Z");
    assert_eq!(
        at("macro_release:forex_factory:US:CPI m/m"),
        "2026-11-27T13:30:00Z"
    );
    assert_eq!(
        at("macro_release:forex_factory:US:Visto tarde"),
        "2026-11-27T12:00:00Z"
    );
    assert_eq!(at("eia_release:wpsr:2026-11-20"), "2026-11-26T16:00:00Z");
    assert_eq!(
        at("gdelt_spike:2026-11-27T14:00:00Z"),
        "2026-11-27T14:05:00Z"
    );
    assert_eq!(at("central_bank_news:fed:a"), "2026-11-27T14:00:00Z");
    assert_eq!(at("tradingview_alert:7"), "2026-11-27T15:00:00Z");
    for missing in [
        "fomc_statement:2026-12-10",
        "Algo menor",
        "Futuro",
        "gdelt_spike:2026-11-27T14:15",
        "gdelt_spike:2026-11-27T15:45",
        "central_bank_news:fed:b",
        "central_bank_news:fed:c",
        "tradingview_alert:8",
    ] {
        assert!(
            !ids.iter().any(|i| i.contains(missing)),
            "{missing}: {ids:?}"
        );
    }
    assert_eq!(
        ids.iter().filter(|i| i.contains("CPI m/m")).count(),
        1,
        "una marca por evento"
    );
    assert_eq!(
        ids.iter().filter(|i| i.starts_with("eia_release")).count(),
        1
    );
    // en orden de hora
    let times: Vec<DateTime<Utc>> = events
        .iter()
        .map(|e| t(e["available_at"].as_str().unwrap()))
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));
}

#[tokio::test]
async fn surprise_uses_the_forecast_seen_before_the_release() {
    let (_, body) = get("GET", Q).await;
    let doc: Value = serde_json::from_str(&body).unwrap();
    let cpi = doc["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["title"] == "CPI m/m")
        .unwrap();
    let m = &cpi["macro"];
    assert_eq!(m["forecast_raw"], "0.3%");
    assert_eq!(m["surprise"]["consensus"], "0.3");
    assert_eq!(m["surprise"]["reference_period"], "2026-10");
    assert!(m["no_surprise_reason"].is_null());
    assert!(
        cpi["source_url"]
            .as_str()
            .unwrap()
            .starts_with("https://api.bls.gov")
    );
    // sin correspondencia en config/calendar_surprise.toml
    let late = doc["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["title"] == "Visto tarde")
        .unwrap();
    assert_eq!(late["macro"]["no_surprise_reason"], "unmapped");
    assert!(late["macro"]["surprise"].is_null());
}

#[tokio::test]
async fn price_move_only_counts_closed_bars() {
    let (_, body) = get("GET", Q).await;
    let doc: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(doc["move_bars"], json!([1, 4]));
    let events = doc["events"].as_array().unwrap();
    let cpi = events.iter().find(|e| e["title"] == "CPI m/m").unwrap();
    // referencia: la vela que cerró a las 13:30 (6006); 1ª: 13:45 (6007); 4ª: 14:30 (6010)
    assert_eq!(cpi["move"]["reference_end"], "2026-11-27T13:30:00Z");
    assert_eq!(cpi["move"]["reference_close"], "6006");
    assert_eq!(cpi["move"]["after"][0]["end"], "2026-11-27T13:45:00Z");
    assert_eq!(cpi["move"]["after"][0]["change"], "1");
    assert_eq!(cpi["move"]["after"][1]["end"], "2026-11-27T14:30:00Z");
    assert_eq!(cpi["move"]["after"][1]["change"], "4");
    // la alerta de las 15:00: la 4ª vela cerraría a las 16:00 (sí) y nunca usa la de las 16:15
    let tv = events
        .iter()
        .find(|e| e["id"] == "tradingview_alert:7")
        .unwrap();
    let after = tv["move"]["after"].as_array().unwrap();
    assert_eq!(after.len(), 2);
    assert_eq!(after[1]["end"], "2026-11-27T16:00:00Z");
    // el FOMC fue antes de la primera vela: sin referencia, sin movimiento
    let f = events
        .iter()
        .find(|e| e["kind"] == "fomc_statement")
        .unwrap();
    assert!(f["move"].is_null());
}

#[test]
fn moving_now_back_hides_what_was_not_yet_published() {
    // a las 13:30 en punto el dato salió, pero el BLS todavía no se leyó (13:31): sin sorpresa
    let now = t("2026-11-27T13:30:00Z");
    let id: InstrumentId = "US500".parse().unwrap();
    let (events, truncated) = assemble(&cfg(), &id, &inputs(), t("2026-11-20T00:00:00Z"), now, now);
    assert!(!truncated);
    assert!(events.iter().all(|e| e.available_at <= now));
    let cpi = events.iter().find(|e| e.title == "CPI m/m").unwrap();
    let m = cpi.macro_.as_ref().unwrap();
    assert!(m.surprise.is_none());
    assert_eq!(m.no_surprise_reason, Some("no_actual"));
    // sin velas cerradas después: la referencia sí, ninguna vela posterior
    assert!(cpi.move_.as_ref().unwrap().after.is_empty());
    assert!(!events.iter().any(|e| e.id.starts_with("gdelt_spike")));
}

#[test]
fn the_cap_keeps_the_newest_events() {
    let mut c = cfg();
    c.max_events = 2;
    let id: InstrumentId = "US500".parse().unwrap();
    let (events, truncated) = assemble(
        &c,
        &id,
        &inputs(),
        t("2026-11-20T00:00:00Z"),
        t(NOW),
        t(NOW),
    );
    assert!(truncated);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].id, "tradingview_alert:7");
}

#[tokio::test]
async fn only_get_with_valid_params() {
    assert!(is_chart_events_route("/api/v1/chart/events"));
    assert!(!is_chart_events_route("/api/v1/chart"));
    assert_eq!(get("POST", Q).await.0, 405);
    for bad in [
        "timeframe=15m",
        "instrument=US500",
        "instrument=US500&timeframe=4h",
        "instrument=US500&timeframe=15m&source=auto",
        "instrument=US500&timeframe=15m&from=ayer",
        "instrument=US500&timeframe=15m&from=2026-11-27T00:00:00Z&to=2026-11-26T00:00:00Z",
        "instrument=US500&timeframe=15m&from=2025-01-01T00:00:00Z",
    ] {
        assert_eq!(get("GET", bad).await.0, 400, "{bad}");
    }
    assert_eq!(get("GET", "instrument=DE40&timeframe=1h").await.0, 404);
    // un ?to futuro se corta en ahora
    let (s, body) = get("GET", &format!("{Q}&to=2027-01-01T00:00:00Z")).await;
    assert_eq!(s, 200);
    let doc: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(doc["to"], NOW);
}
