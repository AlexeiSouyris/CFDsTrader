//! Lectura de la foto de buques tanque desde PostgreSQL **real** (#1048, #1049). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Inserta con SQL
//! directo, con MMSI de prueba al azar ('96' adelante) y horas propias, y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn put(s: &PgStore, mmsi: &str, at: DateTime<Utc>, floating: bool) {
    sqlx::query(
        "INSERT INTO tanker_estimates
            (mmsi, computed_at, category, lat, lon, zone_id, position_at, load_state, cargo_t,
             floating_storage)
         VALUES ($1, $2, 'tanker_crude', 25.9, 56.6, 'chokepoint6', $2, 'laden', 250000, $3)",
    )
    .bind(mmsi)
    .bind(at)
    .bind(floating)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn only_the_newest_snapshot_in_the_window() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(10_000_000);
    let mmsi = format!("96{n:07}");
    // Una hora al azar de un futuro lejano, para no cruzar datos reales ni de otras corridas.
    let base = DateTime::<Utc>::from_timestamp(3_786_912_000 + n * 600, 0).unwrap();
    put(&s, &mmsi, base, false).await;
    put(&s, &mmsi, base + TimeDelta::hours(1), true).await;
    put(&s, &mmsi, base + TimeDelta::hours(2), false).await;

    let until = base + TimeDelta::minutes(90);
    let rows = s
        .tankers_latest(until - TimeDelta::hours(3), until)
        .await
        .unwrap();
    let mine: Vec<_> = rows.iter().filter(|r| r.mmsi == mmsi).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].computed_at, base + TimeDelta::hours(1));
    assert!(mine[0].floating_storage);
    assert_eq!(mine[0].cargo_t, Some(250_000.0));
}
