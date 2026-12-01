//! Lectura del brief diario desde PostgreSQL **real** (#1123). Necesita `DATABASE_URL`; está
//! marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Inserta con SQL directo días de un
//! futuro lejano al azar y no borra nada (la tabla es de solo agregar).

use cfds_storage::PgStore;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

async fn put(s: &PgStore, at: DateTime<Utc>, text: &str) {
    let day = at.date_naive();
    let doc = serde_json::json!({
        "brief_date": day.to_string(), "generator": "plantilla", "text": text
    });
    sqlx::query(
        "INSERT INTO daily_briefs (brief_date, generated_at, generator, document)
         VALUES ($1, $2, 'plantilla', $3::jsonb)",
    )
    .bind(day)
    .bind(at)
    .bind(doc.to_string())
    .execute(s.pool())
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn latest_version_of_a_day_never_the_future() {
    let s = store().await;
    let n = Utc::now().timestamp_micros().rem_euclid(300_000);
    // Un día propio entre los años 2200 y ~3000.
    let day = NaiveDate::from_ymd_opt(2200, 1, 1).unwrap() + TimeDelta::days(n);
    let six = day.and_hms_opt(6, 0, 0).unwrap().and_utc();
    put(&s, six, "primera").await;
    put(&s, six + TimeDelta::hours(1), "segunda").await;

    let text = |v: Option<serde_json::Value>| v.map(|d| d["text"].as_str().unwrap().to_owned());
    let got = s.daily_brief(Some(day), six + TimeDelta::hours(2)).await;
    assert_eq!(text(got.unwrap()).as_deref(), Some("segunda"));
    // A las 06:30 la segunda versión todavía no existía.
    let got = s.daily_brief(Some(day), six + TimeDelta::minutes(30)).await;
    assert_eq!(text(got.unwrap()).as_deref(), Some("primera"));
    // Antes de armarse, nada de ese día.
    let got = s.daily_brief(Some(day), six - TimeDelta::minutes(1)).await;
    assert_eq!(got.unwrap(), None);
}
