//! Lectura de los pasos estrechos desde PostgreSQL **real** (ADR 0022, #998). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Las tablas son de
//! solo agregar y las escribe Python: el test inserta con SQL directo, con un paso que ninguna
//! config usa (`chokepoint997`) y fechas al azar antes de 1900, y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

const ID: &str = "chokepoint997";

fn base() -> NaiveDate {
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(300_000);
    NaiveDate::from_ymd_opt(1000, 1, 1).unwrap() + TimeDelta::days(n)
}

fn at(d: NaiveDate, hours: i64) -> DateTime<Utc> {
    d.and_hms_opt(0, 0, 0).unwrap().and_utc() + TimeDelta::hours(hours)
}

async fn day(s: &PgStore, d: NaiveDate, n: i32, read: DateTime<Utc>) {
    day_for(s, ID, d, n, read).await;
}

async fn day_for(s: &PgStore, id: &str, d: NaiveDate, n: i32, read: DateTime<Utc>) {
    sqlx::query(
        "INSERT INTO chokepoint_transit_days
            (chokepoint_id, portname, date, n_tanker, n_total, capacity_tanker, available_at,
             source_url)
         VALUES ($1, 'Test Strait', $2, $3, 100, 2000000, $4, 'https://example.test')",
    )
    .bind(id)
    .bind(d)
    .bind(n)
    .bind(read)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn latest_version_of_each_day_until_now() {
    let s = store().await;
    let d1 = base();
    let d2 = d1 + TimeDelta::days(1);
    let d3 = d2 + TimeDelta::days(1);
    day(&s, d1, 10, at(d3, 30)).await;
    day(&s, d2, 20, at(d3, 30)).await;
    day(&s, d2, 21, at(d3, 200)).await; // revisión
    day(&s, d3, 30, at(d3, 200)).await;
    let ids = vec![ID.to_string()];

    let before = s
        .chokepoint_latest_days(&ids, at(d3, 100), 10)
        .await
        .unwrap();
    let v: Vec<(NaiveDate, i32)> = before.iter().map(|r| (r.date, r.n_tanker)).collect();
    assert_eq!(v, vec![(d1, 10), (d2, 20)]);

    let after = s
        .chokepoint_latest_days(&ids, at(d3, 200), 2)
        .await
        .unwrap();
    let v: Vec<(NaiveDate, i32)> = after.iter().map(|r| (r.date, r.n_tanker)).collect();
    assert_eq!(v, vec![(d2, 21), (d3, 30)]);
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn latest_conflict_count_until_now() {
    let s = store().await;
    let d = base();
    for (h, n) in [(1, 5), (2, 7)] {
        sqlx::query(
            "INSERT INTO chokepoint_conflict_counts
                (chokepoint_id, computed_at, window_days, countries, quad_classes, n_events)
             VALUES ($1, $2, 7, ARRAY['ZZ'], ARRAY[4]::SMALLINT[], $3)",
        )
        .bind(ID)
        .bind(at(d, h))
        .bind(n)
        .execute(s.pool())
        .await
        .unwrap();
    }
    let ids = vec![ID.to_string()];
    let got = s.chokepoint_latest_conflict(&ids, at(d, 1)).await.unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].n_events, got[0].computed_at), (5, at(d, 1)));
    let got = s.chokepoint_latest_conflict(&ids, at(d, 2)).await.unwrap();
    assert_eq!(got[0].n_events, 7);
}

async fn cell(s: &PgStore, d: NaiveDate, lat: f64, hours: f32, read: DateTime<Utc>) {
    sqlx::query(
        "INSERT INTO chokepoint_presence_days
            (zone_id, chokepoint_id, date, lat, lon, hours, vessels, vessel_types, dataset,
             available_at)
         VALUES ($1, $1, $2, $3, 56.4, $4, 2, 'cargo', 'public-global-presence:v3.0', $5)",
    )
    .bind(ID)
    .bind(d)
    .bind(lat)
    .bind(hours)
    .bind(read)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn presence_last_day_last_version_until_now() {
    let s = store().await;
    let d1 = base();
    let d2 = d1 + TimeDelta::days(1);
    cell(&s, d1, 26.5, 10.0, at(d2, 80)).await;
    cell(&s, d2, 26.5, 4.0, at(d2, 100)).await;
    // Versión nueva de d2 (GFW completó el día): dos celdas.
    cell(&s, d2, 26.5, 6.0, at(d2, 120)).await;
    cell(&s, d2, 26.6, 1.0, at(d2, 120)).await;
    let ids = vec![ID.to_string()];

    let early = s
        .chokepoint_presence_latest(&ids, at(d2, 90))
        .await
        .unwrap();
    assert_eq!(early.len(), 1);
    assert_eq!((early[0].date, early[0].hours), (d1, 10.0));

    let mid = s
        .chokepoint_presence_latest(&ids, at(d2, 110))
        .await
        .unwrap();
    assert_eq!(mid.len(), 1);
    assert_eq!((mid[0].date, mid[0].hours), (d2, 4.0));

    let late = s
        .chokepoint_presence_latest(&ids, at(d2, 130))
        .await
        .unwrap();
    let v: Vec<(f64, f32)> = late.iter().map(|r| (r.lat, r.hours)).collect();
    assert_eq!(v, vec![(26.5, 6.0), (26.6, 1.0)]);
}

/// ITC (#1119): todas las versiones de PortWatch y el último valor de cada hora de GDELT y del AIS.
#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn tension_inputs_all_versions_and_hourly_last() {
    let s = store().await;
    let d1 = base();
    let d2 = d1 + TimeDelta::days(1);
    // Otro paso: los tests corren en paralelo y `base()` puede dar fechas cercanas.
    const ID: &str = "chokepoint996";
    day_for(&s, ID, d1, 10, at(d2, 30)).await;
    day_for(&s, ID, d1, 11, at(d2, 40)).await; // revisión
    day_for(&s, ID, d2, 20, at(d2, 90)).await; // después de `until`
    let ids = vec![ID.to_string()];
    let v = s
        .chokepoint_transit_versions(&ids, d1, at(d2, 50))
        .await
        .unwrap();
    let got: Vec<i32> = v.iter().map(|r| r.n_tanker).collect();
    assert_eq!(got, vec![10, 11]);

    for (m, n) in [(10, 5), (40, 7), (70, 9)] {
        sqlx::query(
            "INSERT INTO chokepoint_conflict_counts
                (chokepoint_id, computed_at, window_days, countries, quad_classes, n_events)
             VALUES ($1, $2, 7, ARRAY['ZZ'], ARRAY[4]::SMALLINT[], $3)",
        )
        .bind(ID)
        .bind(at(d1, 0) + TimeDelta::minutes(m))
        .bind(n)
        .execute(s.pool())
        .await
        .unwrap();
    }
    let c = s
        .chokepoint_conflict_hourly(&ids, at(d1, 0), at(d2, 0))
        .await
        .unwrap();
    let got: Vec<String> = c.iter().map(|r| r.value.to_string()).collect();
    assert_eq!(got, vec!["7", "9"]);

    for (m, ratio, state) in [
        (5, Some(0.9_f32), "normal"),
        (15, Some(0.5), "reducido"),
        (25, None, "sin_datos"),
    ] {
        sqlx::query(
            "INSERT INTO chokepoint_ais_status
                (chokepoint_id, computed_at, window_hours, n_recent, baseline_windows, ratio,
                 coverage, state)
             VALUES ($1, $2, 6, 3, 10, $3, 1.0, $4)",
        )
        .bind(ID)
        .bind(at(d1, 0) + TimeDelta::minutes(m))
        .bind(ratio)
        .bind(state)
        .execute(s.pool())
        .await
        .unwrap();
    }
    let a = s
        .chokepoint_ais_ratio_hourly(&ids, at(d1, 0), at(d2, 0))
        .await
        .unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].value.to_string(), "0.5");
}
