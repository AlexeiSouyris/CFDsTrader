//! Lecturas de la línea de tiempo del gráfico (#1034) desde PostgreSQL **real**. Necesita
//! `DATABASE_URL` de una base `cfds_test…`; está marcado `#[ignore]` y el CI lo corre con
//! `-- --ignored`. Las tablas son de solo agregar: el test inserta filas propias en un día lejano
//! distinto por corrida y no borra nada. Cada lectura respeta su `until` (sin mirar el futuro).

use cfds_storage::PgStore;
use chrono::{DateTime, Days, NaiveDate, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

/// Un viernes lejano, distinto en cada corrida, a las 00:00 UTC.
fn friday() -> DateTime<Utc> {
    let n = cfds_storage::test_db::unique_number() % 20_000;
    // 2100-01-01 es viernes
    NaiveDate::from_ymd_opt(2100, 1, 1)
        .unwrap()
        .checked_add_days(Days::new(n * 7))
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn chart_event_readers_respect_until() {
    let s = store().await;
    let day = friday();
    let at = day + TimeDelta::hours(13) + TimeDelta::minutes(30);
    let event = format!("Test {}", day.timestamp());
    let ex = |sql: &'static str| sqlx::query(sql);

    ex(
        "INSERT INTO calendar_estimates (source, event, country, scheduled_at, forecast_raw,
            previous_raw, forecast_value, previous_value, unit, seen_at)
        VALUES ('forex_factory', $1, 'US', $2, '0.3%', '0.2%', 0.3, 0.2, 'percent', $3)",
    )
    .bind(&event)
    .bind(at)
    .bind(at - TimeDelta::days(1))
    .execute(s.pool())
    .await
    .unwrap();
    let est = s
        .calendar_estimates_between(at, at, at)
        .await
        .unwrap()
        .into_iter()
        .filter(|e| e.event == event)
        .collect::<Vec<_>>();
    assert_eq!(est.len(), 1);
    assert_eq!(est[0].forecast_raw.as_deref(), Some("0.3%"));
    let early = s
        .calendar_estimates_between(at, at, at - TimeDelta::days(2))
        .await
        .unwrap();
    assert!(!early.iter().any(|e| e.event == event), "vista después");

    let period = format!("{}", day.format("%Y-%m"));
    let series = format!("T{}", day.timestamp() % 1_000_000_000);
    ex(
        "INSERT INTO release_actuals (source, series_id, reference_period, value, unit, vintage,
            released_at, retrieved_at, source_url)
        VALUES ('bls', $1, $2, 320.5, 'level', 'first', $3, $4, 'https://api.bls.gov/x')",
    )
    .bind(&series)
    .bind(&period)
    .bind(at)
    .bind(at + TimeDelta::minutes(1))
    .execute(s.pool())
    .await
    .unwrap();
    let mine = |v: Vec<cfds_core::ReleaseActual>| {
        v.into_iter()
            .filter(|a| a.series_id == series)
            .collect::<Vec<_>>()
    };
    assert!(mine(s.release_actuals_between(at, at, at).await.unwrap()).is_empty());
    let got = mine(
        s.release_actuals_between(at, at, at + TimeDelta::minutes(1))
            .await
            .unwrap(),
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].value.to_string(), "320.5");

    let eia_at = day + TimeDelta::days(5) + TimeDelta::hours(15) + TimeDelta::minutes(30);
    ex(
        "INSERT INTO eia_releases (report, period_end, status, scheduled_at, published_at,
            time_rule, source_url)
        VALUES ('wpsr', $1, 'scheduled', $2, $3, 'schedule_standard', 'https://www.eia.gov/x')
        ON CONFLICT DO NOTHING",
    )
    .bind(day.date_naive())
    .bind(eia_at)
    .bind(day + TimeDelta::days(1))
    .execute(s.pool())
    .await
    .unwrap();
    let rows = s
        .eia_releases_between(eia_at, eia_at, eia_at)
        .await
        .unwrap();
    assert!(rows.iter().any(|r| r.period_end == day.date_naive()));
    assert!(
        !s.eia_releases_between(eia_at, eia_at, day)
            .await
            .unwrap()
            .iter()
            .any(|r| r.period_end == day.date_naive())
    );

    // un lote de GDELT con 3 eventos, disponible 10 minutos después del lote
    let batch = day + TimeDelta::hours(2);
    let available = batch + TimeDelta::minutes(10);
    for k in 0..3_i64 {
        ex(
            "INSERT INTO gdelt_events (global_event_id, batch_at, available_at, retrieved_at,
                event_date, event_code, event_base_code, event_root_code, quad_class,
                goldstein_scale, num_mentions, num_sources, num_articles, avg_tone, source_url)
            VALUES ($1, $2, $3, $3, $4, '190', '190', '19', 4, -10, 1, 1, 1, -5, 'x')",
        )
        .bind(4_000_000_000_000 + day.timestamp() / 60 + k)
        .bind(batch)
        .bind(available)
        .bind(day.date_naive())
        .execute(s.pool())
        .await
        .unwrap();
    }
    let lots = s
        .gdelt_batch_counts(day, day + TimeDelta::days(1), available, 3)
        .await
        .unwrap();
    let lot = lots.iter().find(|l| l.batch_at == batch).unwrap();
    assert_eq!((lot.events, lot.material_conflict), (3, 3));
    assert_eq!(lot.top_root_code, "19");
    assert!(
        !s.gdelt_batch_counts(day, day + TimeDelta::days(1), available, 4)
            .await
            .unwrap()
            .iter()
            .any(|l| l.batch_at == batch),
        "menos que el mínimo"
    );
    assert!(
        !s.gdelt_batch_counts(day, day + TimeDelta::days(1), batch, 1)
            .await
            .unwrap()
            .iter()
            .any(|l| l.batch_at == batch),
        "todavía no disponible"
    );

    let published = day + TimeDelta::hours(14);
    let id = format!("chart-{}", day.timestamp());
    ex(
        "INSERT INTO news_items (source, feed, item_id, title, url, published_at, retrieved_at)
        VALUES ('fed', 'press_monetary', $1, 'Titular', 'https://www.example.org/x', $2, $2)",
    )
    .bind(&id)
    .bind(published)
    .execute(s.pool())
    .await
    .unwrap();
    let feeds = [("fed".to_owned(), "press_monetary".to_owned())];
    let news = s
        .news_between(&feeds, day, published, published, 100)
        .await
        .unwrap();
    assert!(news.iter().any(|n| n.item_id == id));
    let other = [("fed".to_owned(), "speeches".to_owned())];
    assert!(
        !s.news_between(&other, day, published, published, 100)
            .await
            .unwrap()
            .iter()
            .any(|n| n.item_id == id)
    );
    assert!(
        !s.news_between(
            &feeds,
            day,
            published,
            published - TimeDelta::seconds(1),
            100
        )
        .await
        .unwrap()
        .iter()
        .any(|n| n.item_id == id)
    );

    let received = day + TimeDelta::hours(15);
    let alert = s
        .insert_tradingview_alert(&cfds_storage::NewTradingViewAlert {
            received_at: received,
            ticker: Some("US500".into()),
            exchange: None,
            interval: None,
            price: None,
            alert_time: None,
            message: "test línea de tiempo".into(),
        })
        .await
        .unwrap();
    let got = s
        .tradingview_alerts_between(day, received, received, 100)
        .await
        .unwrap();
    assert!(got.iter().any(|a| a.seq == alert.seq));
    assert!(
        !s.tradingview_alerts_between(day, received, received - TimeDelta::seconds(1), 100)
            .await
            .unwrap()
            .iter()
            .any(|a| a.seq == alert.seq)
    );
}
