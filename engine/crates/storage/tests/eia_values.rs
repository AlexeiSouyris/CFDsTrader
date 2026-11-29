//! Lectura de los valores semanales de la EIA desde PostgreSQL **real** (ADR 0021, #882).
//! Necesita `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. La tabla
//! es de solo agregar y la escribe Python: el test inserta con SQL directo una serie propia por
//! corrida (`PET.ZZT<n>.W`, que ninguna config usa) y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, NaiveDate, TimeDelta, TimeZone, Utc};
use rust_decimal::Decimal;

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn insert(
    s: &PgStore,
    id: &str,
    week: NaiveDate,
    v: i64,
    vintage: &str,
    read: DateTime<Utc>,
) {
    sqlx::query(
        "INSERT INTO eia_weekly_values
            (series_id, period_end, value, unit, vintage, released_at, retrieved_at, source_url)
         VALUES ($1, $2, $3, 'thousand_barrels', $4, $5 - interval '1 hour', $5,
                 'https://api.eia.gov/v2/seriesid/X')",
    )
    .bind(id)
    .bind(week)
    .bind(Decimal::from(v))
    .bind(vintage)
    .bind(read)
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn latest_read_of_each_week_until_now() {
    let s = store().await;
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(1_000_000_000_000);
    let id = format!("PET.ZZT{n}.W");
    let w1 = NaiveDate::from_ymd_opt(2026, 11, 6).unwrap();
    let w2 = w1 + TimeDelta::days(7);
    let w3 = w2 + TimeDelta::days(7);
    let t = |d: u32, h: u32| Utc.with_ymd_and_hms(2026, 11, d, h, 0, 0).unwrap();
    insert(&s, &id, w1, 10, "revised", t(12, 16)).await;
    insert(&s, &id, w2, 20, "first", t(18, 16)).await;
    insert(&s, &id, w2, 21, "revised", t(25, 16)).await;
    insert(&s, &id, w3, 30, "first", t(25, 16)).await;
    let ids = vec![id.clone()];

    // Antes de la revisión del 25-11: la semana 2 vale 20 y la 3 todavía no existe.
    let before = s.eia_latest_weeks(&ids, t(25, 15), 10).await.unwrap();
    let v: Vec<(NaiveDate, Decimal)> = before.iter().map(|r| (r.period_end, r.value)).collect();
    assert_eq!(v, vec![(w1, Decimal::from(10)), (w2, Decimal::from(20))]);

    // Después: la última lectura de cada semana, y solo las 2 últimas semanas.
    let after = s.eia_latest_weeks(&ids, t(25, 16), 2).await.unwrap();
    let v: Vec<(NaiveDate, Decimal, &str)> = after
        .iter()
        .map(|r| (r.period_end, r.value, r.vintage.as_str()))
        .collect();
    assert_eq!(
        v,
        vec![
            (w2, Decimal::from(21), "revised"),
            (w3, Decimal::from(30), "first")
        ]
    );
}
