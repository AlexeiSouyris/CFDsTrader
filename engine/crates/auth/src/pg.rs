//! [`AuthStore`] en PostgreSQL (migración `0060_auth.sql`). El gateway abre la sesión de la base
//! en solo lectura: cada escritura va en una transacción que se declara de escritura y toca solo
//! las tablas de este módulo.

use chrono::{DateTime, Utc};
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::{Postgres, Transaction};

use crate::store::{Account, AuthStore, EnrollCode, NewEvent, OWNER, Session};

/// La tienda en PostgreSQL.
#[derive(Debug, Clone)]
pub struct PgAuthStore {
    pool: PgPool,
}

fn err(e: sqlx::Error) -> String {
    format!("auth: base de datos: {e}")
}

impl PgAuthStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Conecta con `url` (pocas conexiones: el ingreso es de una persona).
    pub async fn connect(url: &str) -> Result<Self, String> {
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(url)
            .await
            .map_err(err)?;
        Ok(Self { pool })
    }

    async fn write(&self) -> Result<Transaction<'static, Postgres>, String> {
        let mut tx = self.pool.begin().await.map_err(err)?;
        sqlx::query("SET TRANSACTION READ WRITE")
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        Ok(tx)
    }

    /// Los últimos `limit` eventos del registro (el más nuevo primero): `(seq, at, kind, detail)`.
    pub async fn latest_events(
        &self,
        limit: i64,
    ) -> Result<Vec<(i64, DateTime<Utc>, String, String)>, String> {
        sqlx::query_as(
            "SELECT seq, at, kind, detail FROM member_auth_events
             ORDER BY at DESC, seq DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(err)
    }
}

type AccountRow = (
    String,
    Option<String>,
    Option<Vec<u8>>,
    i64,
    i32,
    Option<DateTime<Utc>>,
    DateTime<Utc>,
);

type CodeRow = (
    DateTime<Utc>,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<Vec<u8>>,
);
type SessionRow = (DateTime<Utc>, DateTime<Utc>, Option<DateTime<Utc>>);

impl AuthStore for PgAuthStore {
    async fn account(&self) -> Result<Option<Account>, String> {
        let row: Option<AccountRow> = sqlx::query_as(
            "SELECT email, password_hash, totp_secret_enc, last_totp_step, failed_attempts,
                    locked_until, enrolled_at
             FROM members WHERE member_id = $1",
        )
        .bind(OWNER)
        .fetch_optional(&self.pool)
        .await
        .map_err(err)?;
        Ok(row.map(|r| Account {
            email: r.0,
            password_hash: r.1,
            totp_secret: r.2,
            last_totp_step: r.3,
            failed_attempts: u32::try_from(r.4).unwrap_or(0),
            locked_until: r.5,
            enrolled_at: r.6,
        }))
    }

    async fn put_enroll_code(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), String> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE member_enroll_codes SET expires_at = $1
             WHERE used_at IS NULL AND expires_at > $1",
        )
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query(
            "INSERT INTO member_enroll_codes (code_hash, created_at, expires_at) VALUES ($1, $2, $3)",
        )
        .bind(hash)
        .bind(created_at)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }

    async fn enroll_code(&self, hash: &str) -> Result<Option<EnrollCode>, String> {
        let row: Option<CodeRow> = sqlx::query_as(
            "SELECT created_at, expires_at, used_at, pending_totp_enc
                 FROM member_enroll_codes WHERE code_hash = $1",
        )
        .bind(hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(err)?;
        Ok(row.map(|r| EnrollCode {
            created_at: r.0,
            expires_at: r.1,
            used_at: r.2,
            pending_totp: r.3,
        }))
    }

    async fn set_pending_totp(&self, hash: &str, sealed: &[u8]) -> Result<(), String> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE member_enroll_codes SET pending_totp_enc = $2
             WHERE code_hash = $1 AND used_at IS NULL",
        )
        .bind(hash)
        .bind(sealed)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }

    async fn complete_enrollment(
        &self,
        code_hash: &str,
        now: DateTime<Utc>,
        account: &Account,
        recovery_hashes: &[String],
    ) -> Result<bool, String> {
        let mut tx = self.write().await?;
        let used = sqlx::query(
            "UPDATE member_enroll_codes SET used_at = $2, pending_totp_enc = NULL
             WHERE code_hash = $1 AND used_at IS NULL AND expires_at > $2",
        )
        .bind(code_hash)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?
        .rows_affected();
        if used != 1 {
            tx.rollback().await.map_err(err)?;
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO members (member_id, email, password_hash, totp_secret_enc, last_totp_step,
                                  failed_attempts, locked_until, enrolled_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, 0, NULL, $6, $6)
             ON CONFLICT (member_id) DO UPDATE SET
               email = EXCLUDED.email, password_hash = EXCLUDED.password_hash,
               totp_secret_enc = EXCLUDED.totp_secret_enc,
               last_totp_step = EXCLUDED.last_totp_step, failed_attempts = 0,
               locked_until = NULL, enrolled_at = EXCLUDED.enrolled_at, updated_at = EXCLUDED.updated_at",
        )
        .bind(OWNER)
        .bind(&account.email)
        .bind(&account.password_hash)
        .bind(&account.totp_secret)
        .bind(account.last_totp_step)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query("DELETE FROM member_recovery_codes WHERE member_id = $1")
            .bind(OWNER)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        for h in recovery_hashes {
            sqlx::query(
                "INSERT INTO member_recovery_codes (code_hash, member_id, created_at)
                 VALUES ($1, $2, $3)",
            )
            .bind(h)
            .bind(OWNER)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;
        Ok(true)
    }

    async fn set_failures(
        &self,
        failures: u32,
        locked_until: Option<DateTime<Utc>>,
    ) -> Result<(), String> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE members SET failed_attempts = $2, locked_until = $3, updated_at = now()
             WHERE member_id = $1",
        )
        .bind(OWNER)
        .bind(i32::try_from(failures).unwrap_or(i32::MAX))
        .bind(locked_until)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }

    async fn accept_totp_step(&self, step: i64) -> Result<bool, String> {
        let mut tx = self.write().await?;
        let n = sqlx::query(
            "UPDATE members SET last_totp_step = $2, updated_at = now()
             WHERE member_id = $1 AND last_totp_step < $2",
        )
        .bind(OWNER)
        .bind(step)
        .execute(&mut *tx)
        .await
        .map_err(err)?
        .rows_affected();
        tx.commit().await.map_err(err)?;
        Ok(n == 1)
    }

    async fn use_recovery_code(&self, hash: &str, now: DateTime<Utc>) -> Result<bool, String> {
        let mut tx = self.write().await?;
        let n = sqlx::query(
            "UPDATE member_recovery_codes SET used_at = $2
             WHERE code_hash = $1 AND member_id = $3 AND used_at IS NULL",
        )
        .bind(hash)
        .bind(now)
        .bind(OWNER)
        .execute(&mut *tx)
        .await
        .map_err(err)?
        .rows_affected();
        tx.commit().await.map_err(err)?;
        Ok(n == 1)
    }

    async fn unused_recovery_codes(&self) -> Result<usize, String> {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM member_recovery_codes WHERE member_id = $1 AND used_at IS NULL",
        )
        .bind(OWNER)
        .fetch_one(&self.pool)
        .await
        .map_err(err)?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    async fn create_session(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), String> {
        let mut tx = self.write().await?;
        sqlx::query(
            "INSERT INTO member_sessions (token_hash, member_id, created_at, expires_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(hash)
        .bind(OWNER)
        .bind(created_at)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }

    async fn session(&self, hash: &str) -> Result<Option<Session>, String> {
        let row: Option<SessionRow> = sqlx::query_as(
            "SELECT created_at, expires_at, revoked_at FROM member_sessions WHERE token_hash = $1",
        )
        .bind(hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(err)?;
        Ok(row.map(|r| Session {
            created_at: r.0,
            expires_at: r.1,
            revoked_at: r.2,
        }))
    }

    async fn revoke_session(&self, hash: &str, now: DateTime<Utc>) -> Result<(), String> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE member_sessions SET revoked_at = $2 WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(hash)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }

    async fn revoke_all_sessions(&self, now: DateTime<Utc>) -> Result<u64, String> {
        let mut tx = self.write().await?;
        let n = sqlx::query(
            "UPDATE member_sessions SET revoked_at = $2
             WHERE member_id = $1 AND revoked_at IS NULL AND expires_at > $2",
        )
        .bind(OWNER)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?
        .rows_affected();
        tx.commit().await.map_err(err)?;
        Ok(n)
    }

    async fn reset_account(&self, now: DateTime<Utc>) -> Result<bool, String> {
        let mut tx = self.write().await?;
        let n = sqlx::query(
            "UPDATE members SET password_hash = NULL, totp_secret_enc = NULL, failed_attempts = 0,
                    locked_until = NULL, updated_at = $2
             WHERE member_id = $1",
        )
        .bind(OWNER)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?
        .rows_affected();
        if n != 1 {
            tx.rollback().await.map_err(err)?;
            return Ok(false);
        }
        sqlx::query("DELETE FROM member_recovery_codes WHERE member_id = $1")
            .bind(OWNER)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        sqlx::query(
            "UPDATE member_sessions SET revoked_at = $2 WHERE member_id = $1 AND revoked_at IS NULL",
        )
        .bind(OWNER)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query(
            "UPDATE member_enroll_codes SET expires_at = $1 WHERE used_at IS NULL AND expires_at > $1",
        )
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)?;
        Ok(true)
    }

    async fn append_event(&self, e: &NewEvent) -> Result<(), String> {
        let mut tx = self.write().await?;
        let detail: String = e.detail.chars().take(300).collect();
        sqlx::query(
            "INSERT INTO member_auth_events (at, member_id, kind, detail) VALUES ($1, $2, $3, $4)",
        )
        .bind(e.at)
        .bind(OWNER)
        .bind(e.kind.as_str())
        .bind(detail)
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)
    }
}
