//! Avisos de las alertas compuestas contra PostgreSQL **real** (#1121). Necesita `DATABASE_URL`;
//! está marcado `#[ignore]` y el CI lo corre con `-- --ignored`. Usa una regla propia de cada
//! corrida y horas del pasado lejano; no borra nada (la tabla es de solo agregar).

use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn insert_dedupe_last_fired_and_recent() {
    let url = cfds_storage::test_db::test_database_url();
    let s = PgStore::connect(&url).await.unwrap();
    s.migrate().await.unwrap();
    let n = Utc::now()
        .timestamp_nanos_opt()
        .unwrap()
        .rem_euclid(1_000_000_000);
    let rule = format!("test_rule_{n}");
    let base = DateTime::<Utc>::from_timestamp(946_684_800 + (n % 10_000_000) * 60, 0).unwrap();
    let conds = serde_json::json!([{ "label": "VIX > 25", "observed": "27.1", "met": true }]);
    assert!(
        s.insert_composite_alert_event(&rule, "Prueba", base, &conds)
            .await
            .unwrap()
    );
    // Misma regla y hora: no duplica.
    assert!(
        !s.insert_composite_alert_event(&rule, "Prueba", base, &conds)
            .await
            .unwrap()
    );
    let later = base + TimeDelta::hours(30);
    s.insert_composite_alert_event(&rule, "Prueba", later, &conds)
        .await
        .unwrap();
    let last = s.composite_alert_last_fired(later).await.unwrap();
    assert!(last.contains(&(rule.clone(), later)));
    // Nada después de `until`.
    let last = s.composite_alert_last_fired(base).await.unwrap();
    assert!(last.contains(&(rule.clone(), base)));
    let recent = s.composite_alert_events(later, 500).await.unwrap();
    let mine: Vec<_> = recent.iter().filter(|e| e.rule_id == rule).collect();
    assert_eq!(mine.len(), 2);
    assert_eq!(mine[0].fired_at, later);
    assert_eq!(mine[0].conditions, conds);
    // Solo agregar.
    let err = sqlx::query("DELETE FROM composite_alert_events WHERE rule_id = $1")
        .bind(&rule)
        .execute(s.pool())
        .await;
    assert!(err.is_err());
}
