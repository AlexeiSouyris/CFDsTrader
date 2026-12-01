//! Lectura de la foto de GEX desde PostgreSQL **real** (#1086). Necesita `DATABASE_URL`; está
//! marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Inserta con SQL directo, con una
//! fuente propia al azar y horas de un futuro lejano, y no borra nada (la tabla es de solo agregar).

use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn put(s: &PgStore, underlying: &str, at: DateTime<Utc>, regime: &str) {
    sqlx::query(
        "INSERT INTO gex_snapshots (source, underlying, retrieved_at, spot, spot_at,
            contracts_used, gamma_source, total_gex, regime, zero_gamma, call_wall, put_wall,
            strikes, top_levels, basis)
         VALUES ('test', $1, $2, 6000, $2 - interval '16 hours', 2, 'black_scholes', 100, $3,
            5950.5, 6100, NULL,
            '[{\"strike\":\"6100\",\"call_gex\":\"100\",\"put_gex\":\"0\",\"net_gex\":\"100\"}]',
            '[\"6100\"]', '[]')",
    )
    .bind(underlying)
    .bind(at)
    .bind(regime)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn newest_snapshot_in_the_window_never_the_future() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(1_000_000);
    let und = format!("T{n:06}");
    let base = DateTime::<Utc>::from_timestamp(3_786_912_000, 0).unwrap();
    put(&s, &und, base, "negative").await;
    put(&s, &und, base + TimeDelta::hours(1), "positive").await;

    let got = s
        .gex_latest(
            &und,
            base - TimeDelta::hours(1),
            base + TimeDelta::minutes(30),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.retrieved_at, base);
    assert_eq!(got.regime, "negative");
    assert_eq!(got.zero_gamma, Some(Decimal::new(59505, 1)));
    assert_eq!(got.put_wall, None);
    assert_eq!(got.strikes[0]["strike"], "6100");

    let none = s
        .gex_latest(&und, base - TimeDelta::hours(3), base - TimeDelta::hours(1))
        .await
        .unwrap();
    assert!(none.is_none());
}
