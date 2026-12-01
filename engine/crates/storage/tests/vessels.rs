//! Lectura de los buques tanque desde PostgreSQL **real** (ADR 0022 fase 2, #1016). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Inserta con SQL
//! directo, con MMSI de prueba al azar ('98' adelante) y horas propias, y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, DurationRound, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn put(s: &PgStore, mmsi: &str, sog: f32, at: DateTime<Utc>) {
    sqlx::query(
        "INSERT INTO ais_positions
            (mmsi, ship_type, zone_id, chokepoint_id, lat, lon, sog, available_at)
         VALUES ($1, 84, 'chokepoint6', 'chokepoint6', 26.5, 56.5, $2, $3)",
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

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn ais_latest_with_statics_track_and_status() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(10_000_000);
    let mmsi = format!("97{n:07}");
    let base = DateTime::<Utc>::from_timestamp(946_684_800 + n * 60, 0).unwrap();
    put(&s, &mmsi, 1.0, base).await;
    put(&s, &mmsi, 2.0, base + TimeDelta::minutes(15)).await;
    sqlx::query(
        "INSERT INTO ais_vessel_statics
            (mmsi, ship_type, category, confidence, basis, destination, available_at)
         VALUES ($1, 84, 'tanker', 'alta', 'prueba', 'SG SIN', $2)",
    )
    .bind(&mmsi)
    .bind(base + TimeDelta::minutes(5))
    .execute(s.pool())
    .await
    .unwrap();
    let rows = s
        .ais_vessels_latest(base - TimeDelta::minutes(1), base + TimeDelta::minutes(30))
        .await
        .unwrap();
    let mine: Vec<_> = rows.iter().filter(|r| r.mmsi == mmsi).collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].sog, Some(2.0));
    let st = mine[0].statics.as_ref().unwrap();
    assert_eq!(st.destination.as_deref(), Some("SG SIN"));
    // Antes de que llegue el estático, no hay estático (sin mirar el futuro).
    assert!(s.ais_static(&mmsi, base).await.unwrap().is_none());
    let track = s
        .ais_track(
            &mmsi,
            base - TimeDelta::minutes(1),
            base + TimeDelta::hours(1),
            10,
        )
        .await
        .unwrap();
    assert_eq!(track.len(), 2);
    assert!(track[0].available_at < track[1].available_at);
    assert!(s.chokepoint_ais_status_latest(base).await.is_ok());
}

/// Flota oscura (#1120): trayectos de buques tanque que pasaron por una caja y horas con datos.
#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn box_tracks_and_box_hours() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(10_000_000);
    let mmsi = format!("96{n:07}");
    let base = DateTime::<Utc>::from_timestamp(946_684_800 + n * 60, 0).unwrap();
    // Dentro de la caja (26.5, 56.5) y, 14 h después, fuera de ella.
    put(&s, &mmsi, 1.0, base).await;
    sqlx::query(
        "INSERT INTO ais_positions (mmsi, ship_type, zone_id, lat, lon, available_at)
         VALUES ($1, 84, 'gulf_of_oman', 24.0, 58.0, $2)",
    )
    .bind(&mmsi)
    .bind(base + TimeDelta::hours(14))
    .execute(s.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ais_vessel_statics (mmsi, ship_type, category, confidence, basis, available_at)
         VALUES ($1, 84, 'tanker_crude', 'baja', 'prueba', $2)",
    )
    .bind(&mmsi)
    .bind(base - TimeDelta::minutes(5))
    .execute(s.pool())
    .await
    .unwrap();
    let boxes = [[26.4, 56.4, 26.6, 56.6]];
    let cats = vec!["tanker_crude".to_string()];
    let (since, until) = (base - TimeDelta::minutes(1), base + TimeDelta::hours(15));
    let rows = s.ais_box_tracks(&boxes, &cats, since, until).await.unwrap();
    let mine: Vec<_> = rows.iter().filter(|r| r.mmsi == mmsi).collect();
    assert_eq!(mine.len(), 2);
    assert_eq!(mine[0].category, "tanker_crude");
    assert_eq!(mine[1].lat, 24.0);
    // Otra categoría: nada.
    let other = vec!["gas_lng".to_string()];
    let none = s
        .ais_box_tracks(&boxes, &other, since, until)
        .await
        .unwrap();
    assert!(none.iter().all(|r| r.mmsi != mmsi));
    let hours = s.ais_box_hours(boxes[0], since, until).await.unwrap();
    assert!(hours.contains(&base.duration_trunc(TimeDelta::hours(1)).unwrap()));
}
