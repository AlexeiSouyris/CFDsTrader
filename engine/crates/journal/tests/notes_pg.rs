//! Notas del Diario en PostgreSQL (#923). Necesitan `DATABASE_URL` de pruebas; están marcados
//! `#[ignore]` y el CI los corre con `-- --ignored` (job de integración).

use cfds_journal::notes::{FollowedPlan, NoteDraft};
use cfds_journal::pg::{JournalError, PgJournal, Recorded};
use cfds_storage::PgStore;
use chrono::{DateTime, Utc};

async fn journal() -> (PgJournal, sqlx::PgPool) {
    let url = cfds_storage::test_db::test_database_url();
    let store = PgStore::connect(&url).await.unwrap();
    store.migrate().await.unwrap();
    let pool = store.pool().clone();
    (PgJournal::new(pool.clone()), pool)
}

/// Un UUID propio de cada test: la tabla es de solo agregar y no se limpia.
fn fresh_id() -> String {
    let n = cfds_storage::test_db::unique_id("n");
    let hex: String = format!("{:x}", md5_like(&n));
    let h = format!("{hex:0>32}");
    format!(
        "{}-{}-4{}-a{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

/// Un hash cualquiera de 128 bits (no criptográfico) para armar ids distintos.
fn md5_like(s: &str) -> u128 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325_u128, |h, b| {
        (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
    })
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn draft(id: &str) -> NoteDraft {
    NoteDraft {
        id: id.to_owned(),
        followed_plan: FollowedPlan::Partly,
        what_happened: "Entré antes del cierre.\nEl stop estaba bien.".into(),
        what_to_change: String::new(),
    }
}

#[tokio::test]
#[ignore = "necesita PostgreSQL (DATABASE_URL)"]
async fn saves_reads_back_and_is_idempotent() {
    let (j, _) = journal().await;
    let id = fresh_id();
    let now = at("2026-11-30T18:04:05.123456789Z");
    let (saved, how) = j.record_note(draft(&id), now).await.unwrap();
    assert_eq!(how, Recorded::Inserted);
    assert_eq!(saved.written_at, at("2026-11-30T18:04:05.123456Z"));
    // otra vez la misma: no duplica y devuelve la hora del primer guardado
    let (again, how) = j
        .record_note(draft(&id), at("2026-12-01T00:00:00Z"))
        .await
        .unwrap();
    assert_eq!((how, &again), (Recorded::Unchanged, &saved));
    // mismo id, otro contenido: conflicto, nada se reescribe
    let other = NoteDraft {
        followed_plan: FollowedPlan::No,
        ..draft(&id)
    };
    assert!(matches!(
        j.record_note(other, now).await,
        Err(JournalError::Conflict { .. })
    ));
    let listed = j.notes(500).await.unwrap();
    let found: Vec<_> = listed.iter().filter(|n| n.id == id).collect();
    assert_eq!(found, [&saved]);
}

#[tokio::test]
#[ignore = "necesita PostgreSQL (DATABASE_URL)"]
async fn newest_first_and_append_only() {
    let (j, pool) = journal().await;
    let (a, b) = (fresh_id(), fresh_id());
    // en el futuro y más tarde en cada corrida: las dos de este test son las más nuevas de la base
    let base = Utc::now() + chrono::Duration::days(36_500);
    j.record_note(draft(&a), base).await.unwrap();
    j.record_note(draft(&b), base + chrono::Duration::seconds(1))
        .await
        .unwrap();
    let top: Vec<String> = j
        .notes(2)
        .await
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(top, [b.clone(), a]);
    // la base no deja editar ni borrar una nota
    for sql in [
        "UPDATE journal_notes SET what_happened = 'otra cosa' WHERE id = $1",
        "DELETE FROM journal_notes WHERE id = $1",
    ] {
        let r = sqlx::query(sql).bind(&b).execute(&pool).await;
        assert!(r.is_err(), "{sql}");
    }
}
