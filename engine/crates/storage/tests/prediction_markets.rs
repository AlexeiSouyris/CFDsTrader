//! Lectura de mercados de predicción desde PostgreSQL **real** (#1130). Necesita
//! `DATABASE_URL`; está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Las tablas son de
//! solo agregar y las escribe Python: el test inserta con SQL directo, con una etiqueta y
//! fechas propias de cada corrida, y no borra nada.

use cfds_storage::PgStore;
use chrono::{TimeDelta, Utc};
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
async fn prediction_latest_snapshot_in_window() {
    let s = store().await;
    let tag = format!("t{}", nanos().rem_euclid(1_000_000_000));
    let now = Utc::now();
    let (old, new) = (now - TimeDelta::hours(2), now - TimeDelta::hours(1));
    for (id, at, bid) in [("a", old, 10), ("a", new, 20), ("b", new, 30)] {
        sqlx::query(
            "INSERT INTO prediction_market_quotes
                (venue, market_id, event_id, event_title, question, tag, yes_bid, retrieved_at)
             VALUES ('polymarket', $1, 'ev', 'Evento', '¿Pasa?', $2, $3, $4)",
        )
        .bind(id)
        .bind(&tag)
        .bind(Decimal::new(bid, 2))
        .bind(at)
        .execute(s.pool())
        .await
        .unwrap();
    }
    let latest = s
        .prediction_latest_snapshot("polymarket", &tag, now - TimeDelta::hours(6), now)
        .await
        .unwrap();
    assert_eq!(latest.len(), 2);
    assert_eq!(latest[0].yes_bid, Some(Decimal::new(20, 2)));
    let earlier = s
        .prediction_latest_snapshot("polymarket", &tag, now - TimeDelta::hours(6), old)
        .await
        .unwrap();
    assert_eq!(earlier.len(), 1);
    assert!(
        s.prediction_latest_snapshot("polymarket", &tag, new, now)
            .await
            .unwrap()
            .is_empty()
    );
}
