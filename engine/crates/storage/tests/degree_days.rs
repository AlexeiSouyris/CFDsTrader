//! Lectura de grados-día desde PostgreSQL **real** (#1130). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Las tablas son de
//! solo agregar y las escribe Python: el test inserta con SQL directo, con una región y
//! fechas propias de cada corrida, y no borra nada.

use cfds_storage::PgStore;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;

async fn store() -> PgStore {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    s
}

fn nanos() -> i64 {
    Utc::now().timestamp_nanos_opt().unwrap()
}

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn degree_days_latest_version_until_at() {
    let s = store().await;
    // Un día al azar antes de 1900 (ningún dato real) en la división 9.
    let d =
        NaiveDate::from_ymd_opt(1000, 1, 1).unwrap() + TimeDelta::days(nanos().rem_euclid(300_000));
    let read = |h: i64| -> DateTime<Utc> {
        (d + TimeDelta::days(1))
            .and_hms_opt(8, 0, 0)
            .unwrap()
            .and_utc()
            + TimeDelta::hours(h)
    };
    for (v, at) in [(10, read(1)), (12, read(50))] {
        sqlx::query(
            "INSERT INTO degree_days (region, kind, weights, date, value, normal, normals_period,
                                      available_at)
             VALUES ('9', 'hdd', 'population', $1, $2, 11, '1981-2010', $3)",
        )
        .bind(d)
        .bind(Decimal::new(v, 0))
        .bind(at)
        .execute(s.pool())
        .await
        .unwrap();
    }
    let before = s.degree_days_between("9", d, d, read(10)).await.unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].value, Decimal::new(10, 0));
    let after = s.degree_days_between("9", d, d, read(60)).await.unwrap();
    assert_eq!(after[0].value, Decimal::new(12, 0));
    assert!(
        s.degree_days_between("9", d, d, read(0))
            .await
            .unwrap()
            .is_empty()
    );
}
