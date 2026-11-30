//! Rutas del broker simulado del gateway (#278): contratos, idempotencia, rechazo por riesgo,
//! anti-CSRF, tamaño y hora de la orden. El broker es el `PaperBroker` real, en memoria y con
//! precios sintéticos; la sesión de solo lectura con el registro se prueba aparte (`#[ignore]`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use cfds_backtest::{
    Commission, CostConfig, DailyRates, ExitConfig, FundingRates, InstrumentCosts,
};
use cfds_broker::{
    Broker, BrokerConfig, CostEstimateError, FundingSetup, MarketSetup, PaperBroker,
};
use cfds_core::{
    Candle, InstrumentId, Order, OrderReport, OrderSide, PaperAccount, PaperMode, Position,
    ReferenceRate, TicketCosts, TicketVerdict, Timeframe,
};
use cfds_gateway::Reply;
use cfds_gateway::ops::{Gate, GateState};
use cfds_gateway::paper::{
    CostQuery, HttpIn, PaperConfig, PaperService, respond_costs, respond_paper,
};
use cfds_journal::{BacktestRun, RunDetail};
use cfds_risk::{InstrumentLimits, RiskConfig};
use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::{Value, json};
use tokio::sync::Mutex;

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const RISK: &str = include_str!("../../../../config/risk.toml");
const BACKTEST: &str = include_str!("../../../../config/backtest.toml");
const BROKER: &str = include_str!("../../broker/tests/fixtures/broker.toml");
const TOKEN: &str = "token-local-de-prueba-123";

fn at(i: i64) -> DateTime<Utc> {
    "2026-11-18T09:00:00Z".parse::<DateTime<Utc>>().unwrap() + TimeDelta::minutes(15 * i)
}

/// El broker simulado real, en memoria (sin registro en la base).
struct MemPaper(Mutex<PaperBroker>, Gate);

impl PaperService for MemPaper {
    async fn preview(&self, order: Order, now: DateTime<Utc>) -> Result<TicketVerdict, String> {
        Ok(self.0.lock().await.preview(&order, now))
    }
    async fn submit(&self, order: Order) -> Result<OrderReport, String> {
        Ok(self.0.lock().await.submit(&order))
    }
    async fn costs(
        &self,
        q: CostQuery,
        now: DateTime<Utc>,
    ) -> Result<Result<TicketCosts, CostEstimateError>, String> {
        Ok(self.0.lock().await.cost_estimate(
            &q.instrument_id,
            q.side,
            q.size,
            q.nights,
            q.price,
            q.priced_at(now),
        ))
    }
    async fn positions(&self, now: DateTime<Utc>) -> Result<Vec<Position>, String> {
        Ok(self.0.lock().await.positions(now))
    }
    async fn account(&self, now: DateTime<Utc>) -> Result<PaperAccount, String> {
        Ok(self.0.lock().await.account(now))
    }
    async fn runs(&self, _limit: u32) -> Result<Vec<BacktestRun>, String> {
        Ok(Vec::new())
    }
    async fn activate_kill_switch(
        &self,
        reason: String,
        now: DateTime<Utc>,
    ) -> Result<Option<PaperAccount>, String> {
        let mut b = self.0.lock().await;
        if b.kill_switch_active() {
            return Ok(None);
        }
        b.activate_kill_switch(format!("Manual: {reason}"), now);
        Ok(Some(b.account(now)))
    }
    fn gate(&self) -> GateState {
        self.1.state()
    }
    /// El detalle de ejemplo de la UI (`ui/src/mocks/backtest-run-detail.json`, #299): el mismo
    /// documento que dibuja Performance sin gateway.
    async fn run_detail(&self, run_id: &str) -> Result<Option<RunDetail>, String> {
        let d = sample_detail();
        Ok((d.run.run_id == run_id).then_some(d))
    }
}

const DETAIL_MOCK: &str = include_str!("../../../../ui/src/mocks/backtest-run-detail.json");

fn sample_detail() -> RunDetail {
    let mock: Value = serde_json::from_str(DETAIL_MOCK).unwrap();
    serde_json::from_value(mock["detail"].clone()).unwrap()
}

fn paper() -> MemPaper {
    paper_with(FundingRates::Constant(dec!(2)))
}

/// Con la serie diaria del tipo de referencia: 1 % el 10-11, 3 % el 16-11 (publicados al otro día).
fn paper_daily() -> MemPaper {
    let rate = |day: &str, published: &str, pct| ReferenceRate {
        series: "ESTR".into(),
        ref_date: day.parse().unwrap(),
        published_at: published.parse().unwrap(),
        rate_pct: pct,
    };
    let daily = DailyRates::new(vec![
        rate("2026-11-10", "2026-11-11T07:00:00Z", dec!(1)),
        rate("2026-11-16", "2026-11-17T07:00:00Z", dec!(3)),
    ])
    .unwrap();
    paper_with(FundingRates::Daily(daily))
}

fn paper_with(rates: FundingRates) -> MemPaper {
    let candles: Vec<Candle> = (0..40)
        .map(|i| Candle {
            instrument_id: "US100".parse().unwrap(),
            timeframe: Timeframe::M15,
            start: at(i),
            open: dec!(100),
            high: dec!(101),
            low: dec!(99),
            close: dec!(100),
            volume: None,
        })
        .collect();
    let market = MarketSetup {
        limits: InstrumentLimits {
            max_leverage: dec!(10),
            margin_pct: dec!(5),
            min_deal_size: Some(dec!(0.01)),
        },
        costs: InstrumentCosts {
            spread: dec!(1),
            tick: dec!(0.1),
            commission: Commission::None,
            funding_admin_fee_pct: dec!(2.5),
            funding_day_count: dec!(365),
        },
        account_to_instrument: cfds_backtest::AccountFx::Same,
        candles,
        funding: FundingSetup {
            cutoff: NaiveTime::from_hms_opt(23, 0, 0).unwrap(),
            tz: chrono_tz::Europe::Madrid,
            rates,
        },
    };
    let cfg = BrokerConfig::from_toml(
        BROKER,
        RiskConfig::from_toml(RISK).unwrap(),
        CostConfig {
            slippage_spread_fraction: dec!(0.1),
            slippage_ticks: dec!(1),
        },
        ExitConfig::from_toml(BACKTEST).unwrap(),
        chrono_tz::Europe::Madrid,
    )
    .unwrap();
    let markets: BTreeMap<InstrumentId, MarketSetup> =
        [("US100".parse().unwrap(), market)].into_iter().collect();
    let gate = Gate::default();
    gate.set(GateState::Ready);
    MemPaper(Mutex::new(PaperBroker::new(cfg, markets)), gate)
}

fn cfg() -> PaperConfig {
    PaperConfig::from_toml(GATEWAY).unwrap()
}

fn order(id: &str, stop: Decimal) -> Value {
    serde_json::to_value(Order {
        order_id: id.parse().unwrap(),
        mode: PaperMode::Paper,
        instrument_id: "US100".parse().unwrap(),
        side: OrderSide::Long,
        stop,
        tp1: None,
        proposal_id: None,
        created_at: at(20),
    })
    .unwrap()
}

async fn call(
    p: Option<&MemPaper>,
    method: &str,
    path: &str,
    token: Option<&str>,
    content_type: Option<&str>,
    body: &[u8],
    now: DateTime<Utc>,
) -> Reply {
    respond_paper(
        p,
        &cfg(),
        Some(TOKEN),
        HttpIn {
            method,
            path,
            token,
            content_type,
            body,
        },
        now,
    )
    .await
}

async fn post(p: &MemPaper, path: &str, body: &Value) -> Reply {
    let bytes = serde_json::to_vec(body).unwrap();
    call(
        Some(p),
        "POST",
        path,
        Some(TOKEN),
        Some("application/json"),
        &bytes,
        at(20),
    )
    .await
}

async fn get(p: &MemPaper, path: &str) -> Reply {
    call(Some(p), "GET", path, None, None, b"", at(29)).await
}

fn validator(name: &str) -> jsonschema::Validator {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts")
        .join(name);
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}

fn assert_valid(schema: &str, body: &str) {
    let doc: Value = serde_json::from_str(body).unwrap();
    let v = validator(schema);
    let docs = doc.as_array().cloned().unwrap_or_else(|| vec![doc]);
    for d in docs {
        let errors: Vec<String> = v.iter_errors(&d).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{schema}: {errors:?}");
    }
}

#[test]
fn the_repo_config_has_safe_limits() {
    let c = cfg();
    assert_eq!(c.token_env, "CFDS_GATEWAY_TOKEN");
    assert!(c.max_body_bytes <= 65_536);
    assert!(c.max_order_age <= TimeDelta::minutes(5));
}

#[tokio::test]
async fn preview_answers_without_effects_and_submit_is_idempotent() {
    let p = paper();
    let v = post(&p, "/api/v1/paper/preview", &order("o1", dec!(98))).await;
    assert_eq!(v.status, 200, "{}", v.body);
    assert_valid("ticket_verdict.v1.schema.json", &v.body);
    assert_eq!(get(&p, "/api/v1/paper/positions").await.body, "[]");

    let first = post(&p, "/api/v1/paper/orders", &order("o1", dec!(98))).await;
    assert_eq!(first.status, 200, "{}", first.body);
    assert_valid("order_report.v1.schema.json", &first.body);
    let again = post(&p, "/api/v1/paper/orders", &order("o1", dec!(98))).await;
    assert_eq!(
        first.body, again.body,
        "el mismo order_id devuelve el mismo informe"
    );

    let positions = get(&p, "/api/v1/paper/positions").await;
    assert_valid("position.v1.schema.json", &positions.body);
    assert_eq!(
        serde_json::from_str::<Value>(&positions.body)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let account = get(&p, "/api/v1/paper/account").await;
    assert_valid("paper_account.v1.schema.json", &account.body);
    assert_eq!(get(&p, "/api/v1/backtest_runs").await.body, "[]");
}

/// Fase 9 (#297): sin la reconciliación al arrancar limpia, o apagándose, no entra ninguna orden.
#[tokio::test]
async fn orders_wait_for_a_clean_start_and_stop_at_shutdown() {
    let p = paper();
    p.1.set(GateState::Starting);
    let r = post(&p, "/api/v1/paper/orders", &order("o1", dec!(98))).await;
    assert_eq!(r.status, 503, "{}", r.body);
    assert!(r.body.contains("reconciliación"));
    // La vista previa (sin efectos) y la lectura siguen.
    assert_eq!(
        post(&p, "/api/v1/paper/preview", &order("o1", dec!(98)))
            .await
            .status,
        200
    );
    assert_eq!(get(&p, "/api/v1/paper/account").await.status, 200);

    p.1.set(GateState::Ready);
    let ok = post(&p, "/api/v1/paper/orders", &order("o1", dec!(98))).await;
    assert_eq!(ok.status, 200, "{}", ok.body);

    p.1.set(GateState::Stopping);
    let r = post(&p, "/api/v1/paper/orders", &order("o2", dec!(98))).await;
    assert_eq!(r.status, 503);
    assert!(r.body.contains("apagando"));
    // Desde la parada no se vuelve atrás.
    p.1.set(GateState::Ready);
    assert_eq!(p.1.state(), GateState::Stopping);
    // Ninguna orden rechazada por la compuerta llegó al broker.
    assert_eq!(p.0.lock().await.journal().len(), 1);
}

#[tokio::test]
async fn the_risk_module_rejects_through_the_route() {
    let p = paper();
    let r = post(&p, "/api/v1/paper/orders", &order("close", dec!(99.5))).await;
    assert_eq!(r.status, 200);
    let doc: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(doc["status"], "rejected");
    assert_eq!(doc["rejection"], "stop_too_close");
    let v = post(&p, "/api/v1/paper/preview", &order("far", dec!(90))).await;
    let doc: Value = serde_json::from_str(&v.body).unwrap();
    assert_eq!(doc["accepted"], false);
    assert_eq!(doc["rejection"], "stop_too_far");
}

#[tokio::test]
async fn writes_need_the_local_token_json_and_a_small_body() {
    let p = paper();
    let body = serde_json::to_vec(&order("o1", dec!(98))).unwrap();
    let path = "/api/v1/paper/orders";
    let json_ct = Some("application/json");
    // Sin cabecera, con otra o con el token de otro largo: 403 (anti-CSRF).
    for token in [None, Some("otro"), Some("token-local-de-prueba-124")] {
        let r = call(Some(&p), "POST", path, token, json_ct, &body, at(20)).await;
        assert_eq!(r.status, 403, "{token:?}");
    }
    // Un formulario de otra web llega como text/plain o form: 415.
    let r = call(
        Some(&p),
        "POST",
        path,
        Some(TOKEN),
        Some("text/plain"),
        &body,
        at(20),
    )
    .await;
    assert_eq!(r.status, 415);
    // Body demasiado grande: 413.
    let big = vec![b' '; cfg().max_body_bytes + 1];
    let r = call(Some(&p), "POST", path, Some(TOKEN), json_ct, &big, at(20)).await;
    assert_eq!(r.status, 413);
    // Sin token configurado en el gateway, la escritura está apagada aunque se mande uno.
    let off = respond_paper(
        Some(&p),
        &cfg(),
        None,
        HttpIn {
            method: "POST",
            path,
            token: Some(TOKEN),
            content_type: json_ct,
            body: &body,
        },
        at(20),
    )
    .await;
    assert_eq!(off.status, 403);
    // Nada de eso abrió una posición.
    assert_eq!(get(&p, "/api/v1/paper/positions").await.body, "[]");
}

#[tokio::test]
async fn bad_orders_and_routes_are_rejected() {
    let p = paper();
    let path = "/api/v1/paper/orders";
    // Modo real, campo inventado o sin stop: no es un order.v1.
    let mut live = order("x", dec!(98));
    live["mode"] = json!("live");
    let mut sized = order("y", dec!(98));
    sized["size"] = json!("10");
    let mut no_stop = order("z", dec!(98));
    no_stop.as_object_mut().unwrap().remove("stop");
    for bad in [live, sized, no_stop] {
        assert_eq!(post(&p, path, &bad).await.status, 400, "{bad}");
    }
    // created_at viejo o en el futuro: nadie elige a qué precio entra.
    let body = serde_json::to_vec(&order("t", dec!(98))).unwrap();
    for now in [
        at(20) + TimeDelta::minutes(5),
        at(20) - TimeDelta::seconds(1),
    ] {
        let r = call(
            Some(&p),
            "POST",
            path,
            Some(TOKEN),
            Some("application/json"),
            &body,
            now,
        )
        .await;
        assert_eq!(r.status, 400);
    }
    // Métodos y rutas.
    assert_eq!(
        call(Some(&p), "GET", path, None, None, b"", at(20))
            .await
            .status,
        405
    );
    assert_eq!(
        call(
            Some(&p),
            "POST",
            "/api/v1/paper/account",
            Some(TOKEN),
            None,
            b"",
            at(20)
        )
        .await
        .status,
        405
    );
    assert_eq!(
        call(
            Some(&p),
            "GET",
            "/api/v1/paper/otra",
            None,
            None,
            b"",
            at(20)
        )
        .await
        .status,
        404
    );
    // Sin broker: 503.
    assert_eq!(
        call(
            None,
            "GET",
            "/api/v1/paper/account",
            None,
            None,
            b"",
            at(20)
        )
        .await
        .status,
        503
    );
}

/// La sesión del gateway es de solo lectura: el registro del broker se escribe solo dentro de la
/// transacción que `insert_paper_order` declara de escritura; cualquier otra escritura falla.
#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn the_read_only_session_writes_only_the_broker_journal() {
    let url = cfds_storage::test_db::test_database_url();
    cfds_storage::PgStore::connect(&url)
        .await
        .unwrap()
        .migrate()
        .await
        .unwrap();
    let ro = cfds_storage::PgStore::connect(&cfds_gateway::read_only_url(&url))
        .await
        .unwrap();
    let id = cfds_storage::test_db::unique_id("gw-ro");
    let decided: Order = serde_json::from_value(order(&id, dec!(98))).unwrap();
    let report = paper().0.lock().await.submit(&decided);
    assert!(ro.insert_paper_order(&decided, &report).await.unwrap());
    // #479: también las pendientes guardadas y su final, cada uno en su transacción de escritura.
    let pid = cfds_storage::test_db::unique_id("gw-ro-pending");
    let pending: Order = serde_json::from_value(order(&pid, dec!(98))).unwrap();
    assert!(ro.insert_paper_pending(&pending).await.unwrap());
    let stored = |p: Vec<Order>| p.iter().any(|o| o.order_id == pending.order_id);
    assert!(stored(ro.paper_pending().await.unwrap()));
    assert!(
        ro.drop_paper_pending(&pid, "prueba", Utc::now())
            .await
            .unwrap()
    );
    assert!(!stored(ro.paper_pending().await.unwrap()));
    let direct = sqlx::query(
        "INSERT INTO paper_orders (order_id, instrument_id, created_at, document)
         VALUES ('gw-ro-direct', 'US100', now(), '{\"order_id\": \"gw-ro-direct\", \"mode\": \"paper\"}')",
    )
    .execute(ro.pool())
    .await;
    assert!(
        direct.is_err(),
        "fuera de esa transacción, la sesión no escribe"
    );
}

/// Resuelve los `$ref` entre contratos con los archivos del repo, sin red.
struct Local;

impl jsonschema::Retrieve for Local {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let name = uri.as_str().rsplit('/').next().ok_or("uri sin archivo")?;
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contracts")
            .join(name);
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

/// #299: el detalle de una corrida, de solo lectura, con el contrato backtest_run_detail.v1.
#[tokio::test]
async fn the_run_detail_route_reads_one_run_with_its_curve_and_trades() {
    let p = paper();
    let id = sample_detail().run.run_id;
    let r = get(&p, &format!("/api/v1/backtest_runs/{id}")).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.content_type, "application/json");
    let doc: Value = serde_json::from_str(&r.body).unwrap();
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../contracts/backtest_run_detail.v1.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = v.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    // tal cual lo guarda el diario: la curva y las operaciones no se recalculan
    let back: RunDetail = serde_json::from_value(doc).unwrap();
    assert_eq!(back, sample_detail());

    // una corrida que no existe
    let missing = get(&p, "/api/v1/backtest_runs/no-existe").await;
    assert_eq!(missing.status, 404);

    // un run_id fuera del formato del contrato
    let long = "a".repeat(101);
    for bad in ["", "con espacio", "..", "a/b", "%2e%2e", long.as_str()] {
        let r = get(&p, &format!("/api/v1/backtest_runs/{bad}")).await;
        assert_eq!(r.status, 400, "{bad:?}: {}", r.body);
    }

    // solo GET, sin token: no escribe nada
    let post = call(
        Some(&p),
        "POST",
        &format!("/api/v1/backtest_runs/{id}"),
        Some(TOKEN),
        Some("application/json"),
        b"{}",
        at(20),
    )
    .await;
    assert_eq!(post.status, 405);

    // sin broker simulado, 503 como las demás rutas
    let down = call(
        None,
        "GET",
        &format!("/api/v1/backtest_runs/{id}"),
        None,
        None,
        b"",
        at(29),
    )
    .await;
    assert_eq!(down.status, 503);
    assert!(cfds_gateway::paper::is_paper_route(
        "/api/v1/backtest_runs/x"
    ));
}

/// #333: el diario del runner de paper se escribe desde la sesión de solo lectura del gateway
/// (su transacción se declara de escritura), y nada más se puede escribir.
#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn the_read_only_session_can_write_the_paper_journal() {
    use cfds_journal::pg::{PgJournal, Recorded};
    use cfds_journal::{BreakdownItem, Direction, Proposal, Signal, Source};
    let url = cfds_storage::test_db::test_database_url();
    let rw = cfds_storage::PgStore::connect(&url).await.unwrap();
    rw.migrate().await.unwrap();
    rw.upsert_instrument(&cfds_core::Instrument {
        id: "US100".parse().unwrap(),
        name: "US Tech 100".into(),
        asset_class: cfds_core::AssetClass::Index,
        currency: cfds_core::Currency::USD,
        exchange_timezone: "America/New_York".into(),
    })
    .await
    .unwrap();
    let ro = cfds_storage::PgStore::connect(&cfds_gateway::read_only_url(&url))
        .await
        .unwrap();
    let tag = cfds_storage::test_db::unique_id("ro");
    let p = Proposal {
        id: format!("{tag}:US100:2026-01-05T10:00:00Z:long"),
        source: Source::Paper,
        run_id: tag.clone(),
        instrument_id: "US100".parse().unwrap(),
        side: Direction::Long,
        signal_at: "2026-01-05T10:00:00Z".parse().unwrap(),
        reference: dec!(100),
        stop: dec!(99),
        tp1: dec!(102),
        size: dec!(1),
        leverage: dec!(1),
        score: 5,
        breakdown: vec![BreakdownItem {
            component: Signal::Trend,
            points: 2,
        }],
        triggers: vec![Signal::CandlePattern],
        shown: None,
    };
    let j = PgJournal::new(ro.pool().clone());
    assert_eq!(j.record(&p, None).await.unwrap(), Recorded::Inserted);
    assert!(
        sqlx::query("UPDATE instruments SET name = name WHERE id = 'US100'")
            .execute(ro.pool())
            .await
            .is_err(),
        "la sesión sigue siendo de solo lectura"
    );
}

/// Kill switch manual (#869): token, confirmación, motivo; activa una vez y nunca desactiva.
#[tokio::test]
async fn the_manual_kill_switch_needs_token_and_confirmation_and_only_activates() {
    let p = paper();
    let path = "/api/v1/paper/kill-switch";
    let ok = json!({"confirm": true, "reason": "lo paro yo"});
    assert_valid(
        "kill_switch_request.v1.schema.json",
        &serde_json::to_string(&ok).unwrap(),
    );
    let bytes = serde_json::to_vec(&ok).unwrap();
    let json_ct = Some("application/json");
    // Sin token: 403 y no se activa.
    let r = call(Some(&p), "POST", path, None, json_ct, &bytes, at(20)).await;
    assert_eq!(r.status, 403);
    // Solo POST.
    let r = call(Some(&p), "GET", path, Some(TOKEN), None, b"", at(20)).await;
    assert_eq!(r.status, 405);
    // Sin confirmar, sin motivo, motivo largo o con saltos de línea, campos de más: 400.
    for bad in [
        json!({"confirm": false, "reason": "x"}),
        json!({"reason": "x"}),
        json!({"confirm": true, "reason": "  "}),
        json!({"confirm": true, "reason": "a".repeat(201)}),
        json!({"confirm": true, "reason": "a\nb"}),
        json!({"confirm": true, "reason": "x", "deactivate": true}),
    ] {
        let r = post(&p, path, &bad).await;
        assert_eq!(r.status, 400, "{bad}");
    }
    assert!(!p.0.lock().await.kill_switch_active());
    // Confirmado: se activa y responde la cuenta con el kill switch y el motivo.
    let r = post(&p, path, &ok).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_valid("paper_account.v1.schema.json", &r.body);
    let a: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(a["kill_switch"]["active"], true);
    assert_eq!(a["kill_switch"]["reason"], "Manual: lo paro yo");
    // Otra vez: 409 y el motivo no cambia.
    let again = json!({"confirm": true, "reason": "otro"});
    let r = post(&p, path, &again).await;
    assert_eq!(r.status, 409);
    let (reason, _) =
        p.0.lock()
            .await
            .kill_switch()
            .map(|(r, t)| (r.to_owned(), t))
            .unwrap();
    assert_eq!(reason, "Manual: lo paro yo");
    // Con el kill switch activo, las órdenes no entran.
    let r = post(&p, "/api/v1/paper/orders", &order("o9", dec!(98))).await;
    let rep: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(rep["status"], "rejected", "{}", r.body);
    // Sin broker: 503.
    let r = call(None, "POST", path, Some(TOKEN), json_ct, &bytes, at(20)).await;
    assert_eq!(r.status, 503);
}

// ---------- Costos previstos (#922) ----------

async fn costs(p: Option<&MemPaper>, method: &str, query: &str) -> Reply {
    respond_costs(p, &cfg(), method, Some(query), at(29)).await
}

#[tokio::test]
async fn costs_answer_the_contract_with_the_last_close() {
    let p = paper();
    let r = costs(
        Some(&p),
        "GET",
        "instrument_id=US100&side=long&size=5&nights=2",
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_valid("ticket_costs.v1.schema.json", &r.body);
    let v: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["reference"], "100");
    assert_eq!(v["price_given"], false);
    // spread 1 × 5 + slippage 2 × 0,2 × 5 = 7, más 2 noches de 100 × 5 × 4,5 % / 365 = 0,12.
    assert_eq!(v["spread"], "5");
    assert_eq!(v["slippage"], "2");
    assert_eq!(v["funding"], "0.12");
    assert_eq!(v["total"], "7.12");
    assert_eq!(v["total_account"], "7.12");
}

#[tokio::test]
async fn costs_with_a_price_and_a_short_that_collects_funding_still_match_the_contract() {
    let p = paper();
    // Corto con €STR 2 % y tasa adm. 2,5 %: paga 0,5 %; con el precio pedido.
    let r = costs(
        Some(&p),
        "GET",
        "instrument_id=US100&side=short&size=1&nights=0&price=21000.5",
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_valid("ticket_costs.v1.schema.json", &r.body);
    let v: Value = serde_json::from_str(&r.body).unwrap();
    assert_eq!(v["reference"], "21000.5");
    assert_eq!(v["price_given"], true);
    assert_eq!(v["total"], "1.4");
}

/// #925 (lección 2.2): con `at`, el tipo de referencia vigente al final de ese día.
#[tokio::test]
async fn costs_at_a_past_day_use_that_days_reference_rate() {
    let p = paper_daily();
    let q =
        |extra: &str| format!("instrument_id=US100&side=long&size=1&nights=1&price=1000{extra}");
    let today = costs(Some(&p), "GET", &q("")).await;
    assert_eq!(today.status, 200, "{}", today.body);
    let v: Value = serde_json::from_str(&today.body).unwrap();
    assert_eq!(v["benchmark_pct"], "3");
    let past = costs(Some(&p), "GET", &q("&at=2026-11-12")).await;
    assert_eq!(past.status, 200, "{}", past.body);
    assert_valid("ticket_costs.v1.schema.json", &past.body);
    let v: Value = serde_json::from_str(&past.body).unwrap();
    assert_eq!(v["benchmark_pct"], "1");
    assert_eq!(v["as_of"], "2026-11-12T23:59:59Z");
    // 1000 × (1 % + 2,5 %) / 365 por noche
    assert_eq!(v["funding"], "0.1");
    // antes de la primera publicación no hay tipo: 409
    let before = costs(Some(&p), "GET", &q("&at=2026-11-10")).await;
    assert_eq!(before.status, 409, "{}", before.body);
    // el día de hoy todavía no terminó
    let r = costs(Some(&p), "GET", &q("&at=2026-11-18")).await;
    assert_eq!(r.status, 400, "{}", r.body);
}

#[tokio::test]
async fn costs_reject_bad_requests() {
    let p = paper();
    let max = cfg().costs_max_nights;
    let too_many = format!("instrument_id=US100&side=long&size=1&nights={}", max + 1);
    for q in [
        "",
        "instrument_id=US100&side=long&size=1",
        "instrument_id=US100&side=up&size=1&nights=0",
        "instrument_id=US100&side=long&size=0&nights=0",
        "instrument_id=US100&side=long&size=-1&nights=0",
        "instrument_id=US100&side=long&size=1e3&nights=0",
        "instrument_id=US100&side=long&size=1&nights=0&price=0",
        "instrument_id=US100&side=long&size=1&nights=-1",
        "instrument_id=US100&side=long&size=1&nights=0&nights=1",
        "instrument_id=US100&side=long&size=1&nights=0&extra=1",
        "instrument_id=us%20100&side=long&size=1&nights=0",
        "instrument_id=US100&side=long&size=1&nights=0&at=2026-11-02",
        "instrument_id=US100&side=long&size=1&nights=0&price=1&at=2026-11-2",
        "instrument_id=US100&side=long&size=1&nights=0&price=1&at=2026-13-01",
        "instrument_id=US100&side=long&size=1&nights=0&price=1&at=2099-01-01",
        too_many.as_str(),
    ] {
        let r = costs(Some(&p), "GET", q).await;
        assert_eq!(r.status, 400, "{q}: {}", r.body);
    }
    let r = costs(
        Some(&p),
        "POST",
        "instrument_id=US100&side=long&size=1&nights=0",
    )
    .await;
    assert_eq!(r.status, 405);
    let r = costs(
        Some(&p),
        "GET",
        "instrument_id=DE40&side=long&size=1&nights=0",
    )
    .await;
    assert_eq!(r.status, 404);
    let r = costs(None, "GET", "instrument_id=US100&side=long&size=1&nights=0").await;
    assert_eq!(r.status, 503);
}
