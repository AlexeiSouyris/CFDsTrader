//! Ruta del brief diario (#1123, épica #1031).
//!
//! `GET /api/v1/brief[?date=YYYY-MM-DD]` → `daily_brief.v1` tal como lo guardó Python
//! (`python -m cfds_intel.brief --guardar`): la última versión del día pedido, o del último día
//! sin `date`. Nunca una versión armada después de ahora. Solo lee.

use std::future::Future;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;

use crate::{Reply, json, param, text};

const BRIEF: &str = "/api/v1/brief";

pub fn is_brief_route(path: &str) -> bool {
    path == BRIEF
}

/// De dónde sale el brief (la base en producción, un doble en los tests).
pub trait BriefSource {
    fn daily_brief(
        &self,
        day: Option<NaiveDate>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Value>, String>> + Send;
}

impl BriefSource for cfds_storage::PgStore {
    async fn daily_brief(
        &self,
        day: Option<NaiveDate>,
        now: DateTime<Utc>,
    ) -> Result<Option<Value>, String> {
        cfds_storage::PgStore::daily_brief(self, day, now)
            .await
            .map_err(|e| e.to_string())
    }
}

/// Atiende `GET /api/v1/brief`.
pub async fn respond_brief<S: BriefSource>(
    source: &S,
    method: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    if method != "GET" {
        return text(405, "solo GET");
    }
    let day = match param(query, "date") {
        None => None,
        Some(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => return text(400, "date tiene que ser AAAA-MM-DD"),
        },
    };
    match source.daily_brief(day, now).await {
        Ok(Some(doc)) => json(&doc, "brief"),
        Ok(None) if day.is_some() => text(404, "no hay brief de ese día"),
        Ok(None) => text(
            503,
            "todavía no hay un brief guardado: correr `python -m cfds_intel.brief --guardar`",
        ),
        Err(e) => {
            eprintln!("gateway: brief: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json as j;
    use std::sync::Mutex;

    struct Fake {
        doc: Option<Value>,
        fail: bool,
        seen: Mutex<Vec<(Option<NaiveDate>, DateTime<Utc>)>>,
    }

    impl BriefSource for Fake {
        async fn daily_brief(
            &self,
            day: Option<NaiveDate>,
            now: DateTime<Utc>,
        ) -> Result<Option<Value>, String> {
            self.seen.lock().unwrap().push((day, now));
            if self.fail {
                Err("db caída".into())
            } else {
                Ok(self.doc.clone())
            }
        }
    }

    fn fake(doc: Option<Value>) -> Fake {
        Fake {
            doc,
            fail: false,
            seen: Mutex::new(Vec::new()),
        }
    }

    fn now() -> DateTime<Utc> {
        "2026-12-01T07:00:00Z".parse().unwrap()
    }

    #[tokio::test]
    async fn latest_and_by_date() {
        let f = fake(Some(j!({"brief_date": "2026-12-01", "text": "x [1]."})));
        let r = respond_brief(&f, "GET", None, now()).await;
        assert_eq!(r.status, 200);
        assert!(r.body.contains("2026-12-01"));
        let r = respond_brief(&f, "GET", Some("date=2026-11-30"), now()).await;
        assert_eq!(r.status, 200);
        let seen = f.seen.lock().unwrap();
        assert_eq!(seen[0], (None, now()));
        assert_eq!(seen[1].0, NaiveDate::from_ymd_opt(2026, 11, 30));
    }

    #[tokio::test]
    async fn errors() {
        let empty = fake(None);
        assert_eq!(respond_brief(&empty, "GET", None, now()).await.status, 503);
        assert_eq!(
            respond_brief(&empty, "GET", Some("date=2026-11-30"), now())
                .await
                .status,
            404
        );
        assert_eq!(
            respond_brief(&empty, "GET", Some("date=30-11-2026"), now())
                .await
                .status,
            400
        );
        assert_eq!(respond_brief(&empty, "POST", None, now()).await.status, 405);
        let broken = Fake {
            fail: true,
            ..fake(None)
        };
        let r = respond_brief(&broken, "GET", None, now()).await;
        assert_eq!(r.status, 500);
        assert!(!r.body.contains("caída"));
    }
}
