//! Lectura de los buques tanque desde PostgreSQL **real** (ADR 0022 fase 2, #1016). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Inserta con SQL
//! directo, con MMSI de prueba al azar ('98' adelante) y horas propias, y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn put(s: &PgStore, mmsi: &str, sog: f32, at: DateTime<Utc>) {
    sqlx::query(
        "INSERT INTO vessel_positions
            (mmsi, ship_type, chokepoint_id, lat, lon, sog, available_at)
         VALUES ($1, 84, 'chokepoint6', 26.5, 56.5, $2, $3)",
    )
    .bind(mmsi)
    .bind(sog)
    .bind(at)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn last_position_of_each_vessel_in_the_window() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(10_000_000);
    let mmsi = format!("98{n:07}");
    // Una hora al azar del pasado lejano, para no cruzar datos reales ni de otras corridas.
    let base = DateTime::<Utc>::from_timestamp(946_684_800 + n * 60, 0).unwrap();
    put(&s, &mmsi, 1.0, base).await;
    put(&s, &mmsi, 2.0, base + TimeDelta::minutes(15)).await;
    put(&s, &mmsi, 3.0, base + TimeDelta::minutes(90)).await;
    let rows = s
        .vessels_latest(base - TimeDelta::minutes(1), base + TimeDelta::minutes(30))
        .await
        .unwrap();
    let mine: Vec<_> = rows.iter().filter(|r| r.mmsi == mmsi).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].sog, Some(2.0));
}
