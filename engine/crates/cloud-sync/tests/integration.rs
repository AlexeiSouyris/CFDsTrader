//! La sincronización contra PostgreSQL de verdad (#962): la base local es la de pruebas
//! (`DATABASE_URL`, que tiene que empezar con `cfds_test`) y la "nube" es una segunda base
//! privada, creada y borrada por el test, con `infra/supabase/schema.sql` aplicado sobre un
//! stub mínimo de Supabase (roles `anon` y `authenticated`, y `auth.uid()`).
//!
//! El sincronizador entra a la nube como `cfds_sync` (`SET ROLE`), así el test prueba también
//! sus permisos y la RLS. Nunca toca Supabase.
//!
//! ```text
//! DATABASE_URL=postgres://…/cfds_test_sync cargo test -p cfds-cloud-sync -- --ignored
//! ```

use std::path::PathBuf;

use cfds_cloud_sync::{CloudSyncConfig, SyncError, SyncState, run};
use cfds_storage::PgStore;
use cfds_storage::test_db::{database_name, test_database_url, unique_number, with_database};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use std::str::FromStr;

const CONFIG: &str = include_str!("../../../../config/cloud_sync.toml");
const SCHEMA: &str = include_str!("../../../../infra/supabase/schema.sql");
const OWNER: &str = "11111111-2222-4333-8444-555555555555";
const OTHER: &str = "99999999-2222-4333-8444-555555555555";

/// Lo mínimo de Supabase que usa el esquema, en un PostgreSQL común. Solo para tests.
const SUPABASE_STUB: &str = r#"
DO $$
BEGIN
    BEGIN CREATE ROLE anon NOLOGIN; EXCEPTION WHEN duplicate_object THEN NULL; END;
    BEGIN CREATE ROLE authenticated NOLOGIN; EXCEPTION WHEN duplicate_object THEN NULL; END;
    BEGIN CREATE ROLE cfds_sync NOLOGIN NOINHERIT; EXCEPTION WHEN duplicate_object THEN NULL; END;
END
$$;
CREATE SCHEMA IF NOT EXISTS auth;
CREATE OR REPLACE FUNCTION auth.uid() RETURNS uuid LANGUAGE sql STABLE AS $f$
    SELECT nullif(current_setting('request.jwt.claims', true)::jsonb ->> 'sub', '')::uuid
$f$;
GRANT USAGE ON SCHEMA auth TO anon, authenticated;
GRANT USAGE ON SCHEMA public TO anon, authenticated;
"#;

struct CloudSim {
    admin: PgPool,
    name: String,
    url: String,
}

impl CloudSim {
    async fn create(admin: &PgPool, local_url: &str) -> Self {
        let local_db = database_name(local_url).unwrap();
        let name = format!("{local_db}_cloud_{}", unique_number() % 1_000_000_000);
        sqlx::raw_sql(AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(admin)
            .await
            .unwrap();
        let url = with_database(local_url, &name);
        let cloud = PgPool::connect(&url).await.unwrap();
        sqlx::raw_sql(SUPABASE_STUB).execute(&cloud).await.unwrap();
        sqlx::raw_sql(SCHEMA).execute(&cloud).await.unwrap();
        cloud.close().await;
        Self {
            admin: admin.clone(),
            name,
            url,
        }
    }

    /// Conexión como el sincronizador (rol cfds_sync).
    async fn as_sync_role(&self) -> PgPool {
        PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::raw_sql("SET ROLE cfds_sync").execute(conn).await?;
                    Ok(())
                })
            })
            .connect(&self.url)
            .await
            .unwrap()
    }

    async fn as_admin(&self) -> PgPool {
        PgPool::connect(&self.url).await.unwrap()
    }

    async fn drop(self) {
        sqlx::raw_sql(AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            self.name
        )))
        .execute(&self.admin)
        .await
        .unwrap();
    }
}

async fn read_only_local(url: &str) -> PgPool {
    let opts = PgConnectOptions::from_str(url)
        .unwrap()
        .options([("default_transaction_read_only", "on")]);
    PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .unwrap()
}

fn state_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "cfds-cloud-sync-{}-{tag}-{}.json",
        std::process::id(),
        unique_number() % 1_000_000
    ))
}

/// Filas locales propias de este test. Devuelve sus claves.
struct Seeded {
    seq_quiz: i64,
    seq_replay: i64,
    note_id: String,
    run_id: String,
    news_id: String,
    gdelt_new: String,
    gdelt_old: String,
    eia_series: String,
}

async fn seed(local: &PgPool) -> Seeded {
    let n = unique_number();
    let catalog = format!("{:064x}", n);
    let quiz = r#"{"lesson_id":"1.2","passed":true,"score_pct":"100.00"}"#;
    let (seq_quiz,): (i64,) = sqlx::query_as(
        "INSERT INTO academy_events (member_id, kind, lesson_id, quiz, catalog_version, recorded_at)
         VALUES ('owner', 'exam_attempt', '1.2', $1::jsonb, $2, now()) RETURNING seq",
    )
    .bind(quiz)
    .bind(&catalog)
    .fetch_one(local)
    .await
    .unwrap();
    let replay = r#"{"passed":true,"levels":{"engine_levels":["26747.80"]}}"#;
    let (seq_replay,): (i64,) = sqlx::query_as(
        "INSERT INTO academy_events (member_id, kind, lesson_id, replay, catalog_version, recorded_at)
         VALUES ('owner', 'exam_attempt', '1.2', $1::jsonb, $2, now()) RETURNING seq",
    )
    .bind(replay)
    .bind(&catalog)
    .fetch_one(local)
    .await
    .unwrap();
    let note_id = new_uuid(n, 1);
    insert_note(local, &note_id, "Seguí el plan, sin mover el stop.").await;
    let run_id = format!("cs-{n}");
    sqlx::query(
        "INSERT INTO backtest_runs (run_id, instruments, timeframe, from_at, to_at, config_sha256,
             initial_equity, costs, metrics, started_at, finished_at)
         VALUES ($1, '[\"US100\"]', '1h', now() - interval '30 days', now() - interval '1 day',
             $2, 10000.123456789012345678, '{}', '{\"sharpe\":\"1.20\"}', now(), now())",
    )
    .bind(&run_id)
    .bind(&catalog)
    .execute(local)
    .await
    .unwrap();
    let news_id = format!("cs-{n}");
    sqlx::query(
        "INSERT INTO news_items (source, feed, item_id, title, url, published_at, retrieved_at)
         VALUES ('fed', 'test', $1, 'Comunicado', 'https://example.org/n', now(), now())",
    )
    .bind(&news_id)
    .execute(local)
    .await
    .unwrap();
    let gdelt_new = format!("20261130120000-{n}");
    let gdelt_old = format!("20261030120000-{n}");
    for (id, age_days) in [(&gdelt_new, 0), (&gdelt_old, 30)] {
        sqlx::query(
            "INSERT INTO gdelt_articles (gkg_record_id, batch_at, available_at, retrieved_at,
                 source_domain, url, title, translated, themes, countries, tone, tone_positive,
                 tone_negative, tone_polarity, word_count)
             VALUES ($1, date_trunc('hour', now()) - make_interval(days => $2),
                 date_trunc('hour', now()) - make_interval(days => $2), now(), 'example.org',
                 'https://example.org/g', 'Título', false, ARRAY['ENV_OIL'], ARRAY['US'],
                 -1.25, 2.5, 3.75, 6.25, 300)",
        )
        .bind(id)
        .bind(age_days)
        .execute(local)
        .await
        .unwrap();
    }
    let eia_series = format!("PET.T{}.W", n % 1_000_000_000_000);
    sqlx::query(
        "INSERT INTO eia_weekly_values (series_id, period_end, value, unit, vintage, retrieved_at,
             source_url)
         VALUES ($1, '2026-11-27', 123.456789012345678901, 'thousand_barrels', 'revised', now(),
             'https://www.eia.gov/x')",
    )
    .bind(&eia_series)
    .execute(local)
    .await
    .unwrap();
    Seeded {
        seq_quiz,
        seq_replay,
        note_id,
        run_id,
        news_id,
        gdelt_new,
        gdelt_old,
        eia_series,
    }
}

fn new_uuid(n: u64, salt: u64) -> String {
    let h = format!("{:016x}{:016x}", n, salt);
    format!(
        "{}-{}-4{}-8{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

async fn insert_note(local: &PgPool, id: &str, text: &str) {
    sqlx::query(
        "INSERT INTO journal_notes (id, followed_plan, what_happened, what_to_change, written_at)
         VALUES ($1, 'yes', $2, '', now())",
    )
    .bind(id)
    .bind(text)
    .execute(local)
    .await
    .unwrap();
}

async fn count(pool: &PgPool, sql: &str, key: &str) -> i64 {
    sqlx::query_as::<_, (i64,)>(AssertSqlSafe(sql))
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
        .0
}

#[tokio::test]
#[ignore = "necesita PostgreSQL de pruebas (DATABASE_URL = cfds_test…)"]
async fn syncs_idempotently_incrementally_and_respects_rls() {
    let local_url = test_database_url();
    let store = PgStore::connect(&local_url).await.unwrap();
    store.migrate().await.unwrap();
    let admin = store.pool().clone();
    let s = seed(&admin).await;
    let sim = CloudSim::create(&admin, &local_url).await;
    let cfg = CloudSyncConfig::from_toml(CONFIG).unwrap();
    let local = read_only_local(&local_url).await;
    let cloud = sim.as_sync_role().await;
    let cloud_admin = sim.as_admin().await;
    let path = state_path("main");
    let mut state = SyncState::load(&path, "sim");

    // Primera corrida: sube lo propio, sin el replay y sin el GDELT viejo.
    let report = run(&local, &cloud, &cfg, OWNER, &mut state, &path)
        .await
        .unwrap();
    assert_eq!(report.tables.len(), cfg.tables.len());
    let (quiz_passed, replay_passed): (Option<bool>, Option<bool>) = sqlx::query_as(
        "SELECT (SELECT replay_passed FROM academy_events WHERE seq = $1),
                (SELECT replay_passed FROM academy_events WHERE seq = $2)",
    )
    .bind(s.seq_quiz)
    .bind(s.seq_replay)
    .fetch_one(&cloud_admin)
    .await
    .unwrap();
    assert_eq!((quiz_passed, replay_passed), (None, Some(true)));
    let replay_col: Option<(String,)> = sqlx::query_as(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_name = 'academy_events' AND column_name = 'replay'",
    )
    .fetch_optional(&cloud_admin)
    .await
    .unwrap();
    assert!(
        replay_col.is_none(),
        "replay (con precios) no existe en la nube"
    );
    let (text, owner): (String, String) =
        sqlx::query_as("SELECT what_happened, owner_id::text FROM journal_notes WHERE id = $1")
            .bind(&s.note_id)
            .fetch_one(&cloud_admin)
            .await
            .unwrap();
    assert_eq!(
        (text.as_str(), owner.as_str()),
        ("Seguí el plan, sin mover el stop.", OWNER)
    );
    // Decimales exactos de punta a punta (nunca pasan por f64).
    let (equity, metrics): (String, String) = sqlx::query_as(
        "SELECT initial_equity::text, metrics::text FROM backtest_runs WHERE run_id = $1",
    )
    .bind(&s.run_id)
    .fetch_one(&cloud_admin)
    .await
    .unwrap();
    assert_eq!(equity, "10000.123456789012345678");
    assert_eq!(metrics, r#"{"sharpe": "1.20"}"#);
    let value: (String,) =
        sqlx::query_as("SELECT value::text FROM eia_weekly_values WHERE series_id = $1")
            .bind(&s.eia_series)
            .fetch_one(&cloud_admin)
            .await
            .unwrap();
    assert_eq!(value.0, "123.456789012345678901");
    let gdelt = "SELECT count(*) FROM gdelt_articles WHERE gkg_record_id = $1";
    assert_eq!(count(&cloud_admin, gdelt, &s.gdelt_new).await, 1);
    assert_eq!(
        count(&cloud_admin, gdelt, &s.gdelt_old).await,
        0,
        "fuera de la ventana"
    );
    let news = "SELECT count(*) FROM news_items WHERE item_id = $1";
    assert_eq!(count(&cloud_admin, news, &s.news_id).await, 1);
    assert!(state.tables.contains_key("journal_notes"));
    assert_eq!(SyncState::load(&path, "sim"), state, "checkpoint guardado");

    // Segunda corrida: nada se duplica, y una nota nueva sube.
    let new_note = new_uuid(unique_number(), 2);
    insert_note(&admin, &new_note, "Entré tarde.").await;
    // Un GDELT viejo que quedó en la nube se poda.
    sqlx::query(
        "INSERT INTO gdelt_articles (owner_id, gkg_record_id, batch_at, available_at, retrieved_at,
             source_domain, url, translated, themes, countries, tone, tone_positive,
             tone_negative, tone_polarity, word_count, inserted_at)
         VALUES ($1::uuid, $2, now() - interval '20 days', now() - interval '20 days', now(),
             'example.org', 'https://example.org/g', false, '{X}', '{}', 0, 0, 0, 0, 0, now())",
    )
    .bind(OWNER)
    .bind(&s.gdelt_old)
    .execute(&cloud_admin)
    .await
    .unwrap();
    let report = run(&local, &cloud, &cfg, OWNER, &mut state, &path)
        .await
        .unwrap();
    let pruned = report
        .tables
        .iter()
        .find(|t| t.table == "gdelt_articles")
        .unwrap()
        .rows_pruned;
    assert!(pruned >= 1);
    assert_eq!(count(&cloud_admin, gdelt, &s.gdelt_old).await, 0, "podado");
    let notes = "SELECT count(*) FROM journal_notes WHERE id = $1";
    assert_eq!(count(&cloud_admin, notes, &new_note).await, 1);
    assert_eq!(
        count(&cloud_admin, notes, &s.note_id).await,
        1,
        "sin duplicar"
    );
    let logs: (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT run_id) FROM cloud_sync_log WHERE owner_id = $1::uuid",
    )
    .bind(OWNER)
    .fetch_one(&cloud_admin)
    .await
    .unwrap();
    assert_eq!(logs.0, 2);

    // RLS: el dueño ve sus filas, otro usuario no ve nada y anon no puede leer.
    let mut tx = cloud_admin.begin().await.unwrap();
    sqlx::raw_sql("SET LOCAL ROLE authenticated")
        .execute(&mut *tx)
        .await
        .unwrap();
    let claims = |sub: &str| format!(r#"{{"sub":"{sub}"}}"#);
    sqlx::query("SELECT set_config('request.jwt.claims', $1, true)")
        .bind(claims(OWNER))
        .execute(&mut *tx)
        .await
        .unwrap();
    let seen: (i64,) = sqlx::query_as("SELECT count(*) FROM journal_notes WHERE id = $1")
        .bind(&s.note_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(seen.0, 1);
    sqlx::query("SELECT set_config('request.jwt.claims', $1, true)")
        .bind(claims(OTHER))
        .execute(&mut *tx)
        .await
        .unwrap();
    let seen: (i64,) = sqlx::query_as("SELECT count(*) FROM journal_notes")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(seen.0, 0, "otro usuario no ve nada");
    let write = sqlx::query("DELETE FROM journal_notes")
        .execute(&mut *tx)
        .await;
    assert!(write.is_err(), "authenticated no puede borrar");
    tx.rollback().await.unwrap();
    for (role, sql) in [
        ("anon", "SELECT count(*) FROM journal_notes"),
        ("cfds_sync", "UPDATE journal_notes SET what_happened = 'x'"),
        ("cfds_sync", "DELETE FROM journal_notes"),
        ("cfds_sync", "DELETE FROM cloud_sync_log"),
    ] {
        let mut tx = cloud_admin.begin().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(format!("SET LOCAL ROLE {role}")))
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("permission denied"),
            "{role}: {sql}: {err}"
        );
        tx.rollback().await.unwrap();
    }

    // Tope de tamaño: con 1 MB no se sube nada.
    let tiny = CONFIG.replace("max_cloud_mb = 400", "max_cloud_mb = 1");
    let tiny = CloudSyncConfig::from_toml(&tiny).unwrap();
    let err = run(&local, &cloud, &tiny, OWNER, &mut state, &path)
        .await
        .unwrap_err();
    assert!(matches!(err, SyncError::CloudTooBig { .. }), "{err}");

    // La base local se abrió en solo lectura.
    let write = sqlx::query("DELETE FROM news_items WHERE item_id = $1")
        .bind(&s.news_id)
        .execute(&local)
        .await;
    assert!(write.is_err());

    local.close().await;
    cloud.close().await;
    cloud_admin.close().await;
    let _ = std::fs::remove_file(&path);
    sim.drop().await;
}
