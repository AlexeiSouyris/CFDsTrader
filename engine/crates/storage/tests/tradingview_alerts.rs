//! `tradingview_alerts` (#944) contra PostgreSQL **real**: se guarda desde una sesión de solo
//! lectura (como el gateway), se lee la más nueva primero y no se modifica ni se borra. Necesita
//! `DATABASE_URL`; marcado `#[ignore]` (el CI lo corre con `-- --ignored`).

use cfds_storage::{NewTradingViewAlert, PgStore};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;

/// La sesión de solo lectura del gateway (`cfds_gateway::read_only_url`).
fn read_only(url: &str) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}options=-c%20default_transaction_read_only%3Don")
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn saved_from_a_read_only_session_newest_first_and_append_only() {
    let url = cfds_storage::test_db::test_database_url();
    let rw = PgStore::connect(&url).await.unwrap();
    rw.migrate().await.unwrap();
    let ro = PgStore::connect(&read_only(&url)).await.unwrap();
    // Hora futura propia de esta corrida: estas alertas son las más nuevas de la tabla. Otros
    // tests (por ejemplo `chart_events.rs`) guardan alertas con horas futuras al azar en la misma
    // base y la tabla es de solo agregar: la hora sale después de la más nueva que ya haya.
    let run = cfds_storage::test_db::unique_id("tv");
    let newest: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT max(received_at) FROM tradingview_alerts")
            .fetch_one(rw.pool())
            .await
            .unwrap();
    let floor =
        DateTime::from_timestamp(Utc::now().timestamp(), 0).unwrap() + TimeDelta::days(3650);
    let t = newest
        .map(|n| DateTime::from_timestamp(n.timestamp(), 0).unwrap() + TimeDelta::days(1))
        .map_or(floor, |n| n.max(floor));
    let first = NewTradingViewAlert {
        received_at: t,
        ticker: Some("US100".into()),
        exchange: Some("CAPITALCOM".into()),
        interval: Some("15".into()),
        price: Some(Decimal::new(2_100_025, 2)),
        alert_time: Some(t - TimeDelta::seconds(5)),
        message: format!("{run} uno"),
    };
    let second = NewTradingViewAlert {
        received_at: t + TimeDelta::seconds(1),
        ticker: None,
        exchange: None,
        interval: None,
        price: None,
        alert_time: None,
        message: format!("{run} dos"),
    };
    let a = ro.insert_tradingview_alert(&first).await.unwrap();
    let b = ro.insert_tradingview_alert(&second).await.unwrap();
    assert!(b.seq > a.seq);
    assert_eq!(a.price, Some(Decimal::new(2_100_025, 2)));
    assert_eq!(a.received_at, t);

    let latest = ro.latest_tradingview_alerts(2).await.unwrap();
    assert_eq!(latest, vec![b.clone(), a.clone()]);
    let doc = serde_json::to_value(&a).unwrap();
    assert_eq!(doc["price"], "21000.25");

    // Solo agregar: ni UPDATE ni DELETE, ni siquiera con una sesión de escritura.
    for sql in [
        "UPDATE tradingview_alerts SET message = 'x' WHERE message LIKE $1",
        "DELETE FROM tradingview_alerts WHERE message LIKE $1",
    ] {
        let err = sqlx::query(sql)
            .bind(format!("{run}%"))
            .execute(rw.pool())
            .await
            .unwrap_err();
        assert!(err.to_string().contains("solo agregar"), "{err}");
    }

    // Las restricciones de la tabla repiten las del contrato.
    let mut bad = second.clone();
    bad.ticker = Some("US 100".into());
    assert!(ro.insert_tradingview_alert(&bad).await.is_err());
    bad = second;
    bad.message = String::new();
    assert!(ro.insert_tradingview_alert(&bad).await.is_err());
}
