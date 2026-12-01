//! Dónde se guarda la cuenta. En producción PostgreSQL ([`crate::pg::PgAuthStore`], migración
//! `0060_auth.sql`); en los tests, [`MemStore`].
//!
//! Lo que se guarda nunca es un secreto en claro: la contraseña como Argon2id, el secreto TOTP
//! cifrado, y los tokens y códigos como SHA-256.

use std::future::Future;
use std::sync::Mutex;

use chrono::{DateTime, Utc};

/// El id de la única cuenta (la del dueño, spec §1.2; el mismo `member_id` que la Academia).
pub const OWNER: &str = "owner";

/// La cuenta del dueño.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// En minúsculas.
    pub email: String,
    /// Hash PHC de Argon2id. `None` después de `auth_reset`.
    pub password_hash: Option<String>,
    /// El secreto TOTP cifrado (`secret::Key::seal`). `None` después de `auth_reset`.
    pub totp_secret: Option<Vec<u8>>,
    /// El último paso TOTP aceptado (un código ya usado no vale de nuevo).
    pub last_totp_step: i64,
    /// Fallos seguidos desde el último ingreso bueno.
    pub failed_attempts: u32,
    pub locked_until: Option<DateTime<Utc>>,
    pub enrolled_at: DateTime<Utc>,
}

impl Account {
    /// `true` si tiene contraseña y TOTP (no está reseteada).
    pub fn active(&self) -> bool {
        self.password_hash.is_some() && self.totp_secret.is_some()
    }
}

/// Un código de alta (guardado como SHA-256).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollCode {
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    /// El secreto TOTP cifrado que se mostró en el QR, hasta confirmar el alta.
    pub pending_totp: Option<Vec<u8>>,
}

/// Una sesión (guardada como SHA-256 del token).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Qué pasó, en el registro de auditoría (`auth_event.v1`, tabla `auth_events`, solo agregar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    EnrollCodeIssued,
    EnrollStarted,
    EnrollFailed,
    EnrollCompleted,
    LoginOk,
    LoginFailed,
    LoginWhileLocked,
    Lockout,
    RecoveryCodeUsed,
    Logout,
    LogoutAll,
    Reset,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EnrollCodeIssued => "enroll_code_issued",
            Self::EnrollStarted => "enroll_started",
            Self::EnrollFailed => "enroll_failed",
            Self::EnrollCompleted => "enroll_completed",
            Self::LoginOk => "login_ok",
            Self::LoginFailed => "login_failed",
            Self::LoginWhileLocked => "login_while_locked",
            Self::Lockout => "lockout",
            Self::RecoveryCodeUsed => "recovery_code_used",
            Self::Logout => "logout",
            Self::LogoutAll => "logout_all",
            Self::Reset => "reset",
        }
    }
}

/// Un evento nuevo. `detail` nunca lleva secretos (ni contraseñas, ni códigos, ni tokens).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    pub at: DateTime<Utc>,
    pub kind: EventKind,
    pub detail: String,
}

/// Las operaciones que necesita el módulo. Cada una es atómica.
pub trait AuthStore: Sync {
    /// La cuenta, si alguna vez se dio de alta (activa o reseteada).
    fn account(&self) -> impl Future<Output = Result<Option<Account>, String>> + Send;

    /// Guarda un código de alta nuevo y anula los anteriores que no se usaron.
    fn put_enroll_code(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), String>> + Send;

    fn enroll_code(
        &self,
        hash: &str,
    ) -> impl Future<Output = Result<Option<EnrollCode>, String>> + Send;

    /// Guarda el secreto TOTP (cifrado) que se mostró para el código `hash`, si no se usó.
    fn set_pending_totp(
        &self,
        hash: &str,
        sealed: &[u8],
    ) -> impl Future<Output = Result<(), String>> + Send;

    /// Termina el alta en una sola transacción: marca el código como usado **solo si** no estaba
    /// usado ni vencido, guarda la cuenta (reemplaza la reseteada) y sus códigos de recuperación
    /// (borra los anteriores). `false` si el código ya no servía (nada cambia).
    fn complete_enrollment(
        &self,
        code_hash: &str,
        now: DateTime<Utc>,
        account: &Account,
        recovery_hashes: &[String],
    ) -> impl Future<Output = Result<bool, String>> + Send;

    /// Guarda los fallos seguidos y el bloqueo.
    fn set_failures(
        &self,
        failures: u32,
        locked_until: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), String>> + Send;

    /// Acepta el paso TOTP `step` **solo si** es posterior al último aceptado. `false` si no
    /// (el código ya se usó, también si dos pedidos llegan a la vez).
    fn accept_totp_step(&self, step: i64) -> impl Future<Output = Result<bool, String>> + Send;

    /// Marca usado el código de recuperación `hash` **solo si** existe y no se usó.
    fn use_recovery_code(
        &self,
        hash: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, String>> + Send;

    /// Códigos de recuperación sin usar.
    fn unused_recovery_codes(&self) -> impl Future<Output = Result<usize, String>> + Send;

    fn create_session(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), String>> + Send;

    fn session(&self, hash: &str) -> impl Future<Output = Result<Option<Session>, String>> + Send;

    fn revoke_session(
        &self,
        hash: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), String>> + Send;

    /// Revoca todas las sesiones vigentes; devuelve cuántas.
    fn revoke_all_sessions(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, String>> + Send;

    /// `auth_reset`: borra contraseña y TOTP, los fallos y los códigos de recuperación, revoca las
    /// sesiones y anula los códigos de alta. `false` si no había cuenta.
    fn reset_account(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, String>> + Send;

    /// Agrega un evento al registro (solo agregar).
    fn append_event(&self, e: &NewEvent) -> impl Future<Output = Result<(), String>> + Send;
}

#[derive(Debug, Default)]
struct Mem {
    account: Option<Account>,
    codes: Vec<(String, EnrollCode)>,
    recovery: Vec<(String, Option<DateTime<Utc>>)>,
    sessions: Vec<(String, Session)>,
    events: Vec<NewEvent>,
}

/// Una tienda en memoria, para los tests (la del gateway incluida).
#[derive(Debug, Default)]
pub struct MemStore(Mutex<Mem>);

impl MemStore {
    fn with<T>(&self, f: impl FnOnce(&mut Mem) -> T) -> T {
        let mut g = match self.0.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        f(&mut g)
    }

    /// Los eventos guardados, en orden.
    pub fn events(&self) -> Vec<NewEvent> {
        self.with(|m| m.events.clone())
    }

    /// La cuenta tal como está guardada (para los tests).
    pub fn stored_account(&self) -> Option<Account> {
        self.with(|m| m.account.clone())
    }

    /// Los hashes de las sesiones guardadas (para los tests: nunca el token).
    pub fn session_hashes(&self) -> Vec<String> {
        self.with(|m| m.sessions.iter().map(|(h, _)| h.clone()).collect())
    }
}

impl AuthStore for MemStore {
    async fn account(&self) -> Result<Option<Account>, String> {
        Ok(self.with(|m| m.account.clone()))
    }

    async fn put_enroll_code(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), String> {
        self.with(|m| {
            for (_, c) in &mut m.codes {
                if c.used_at.is_none() && c.expires_at > created_at {
                    c.expires_at = created_at;
                }
            }
            m.codes.push((
                hash.to_owned(),
                EnrollCode {
                    created_at,
                    expires_at,
                    used_at: None,
                    pending_totp: None,
                },
            ));
        });
        Ok(())
    }

    async fn enroll_code(&self, hash: &str) -> Result<Option<EnrollCode>, String> {
        Ok(self.with(|m| {
            m.codes
                .iter()
                .find(|(h, _)| h == hash)
                .map(|(_, c)| c.clone())
        }))
    }

    async fn set_pending_totp(&self, hash: &str, sealed: &[u8]) -> Result<(), String> {
        self.with(|m| {
            if let Some((_, c)) = m
                .codes
                .iter_mut()
                .find(|(h, c)| h == hash && c.used_at.is_none())
            {
                c.pending_totp = Some(sealed.to_vec());
            }
        });
        Ok(())
    }

    async fn complete_enrollment(
        &self,
        code_hash: &str,
        now: DateTime<Utc>,
        account: &Account,
        recovery_hashes: &[String],
    ) -> Result<bool, String> {
        Ok(self.with(|m| {
            let Some((_, c)) = m
                .codes
                .iter_mut()
                .find(|(h, c)| h == code_hash && c.used_at.is_none() && c.expires_at > now)
            else {
                return false;
            };
            c.used_at = Some(now);
            c.pending_totp = None;
            m.account = Some(account.clone());
            m.recovery = recovery_hashes.iter().map(|h| (h.clone(), None)).collect();
            true
        }))
    }

    async fn set_failures(
        &self,
        failures: u32,
        locked_until: Option<DateTime<Utc>>,
    ) -> Result<(), String> {
        self.with(|m| {
            if let Some(a) = &mut m.account {
                a.failed_attempts = failures;
                a.locked_until = locked_until;
            }
        });
        Ok(())
    }

    async fn accept_totp_step(&self, step: i64) -> Result<bool, String> {
        Ok(self.with(|m| match &mut m.account {
            Some(a) if a.last_totp_step < step => {
                a.last_totp_step = step;
                true
            }
            _ => false,
        }))
    }

    async fn use_recovery_code(&self, hash: &str, now: DateTime<Utc>) -> Result<bool, String> {
        Ok(self.with(|m| {
            match m
                .recovery
                .iter_mut()
                .find(|(h, used)| h == hash && used.is_none())
            {
                Some((_, used)) => {
                    *used = Some(now);
                    true
                }
                None => false,
            }
        }))
    }

    async fn unused_recovery_codes(&self) -> Result<usize, String> {
        Ok(self.with(|m| m.recovery.iter().filter(|(_, u)| u.is_none()).count()))
    }

    async fn create_session(
        &self,
        hash: &str,
        created_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<(), String> {
        self.with(|m| {
            m.sessions.push((
                hash.to_owned(),
                Session {
                    created_at,
                    expires_at,
                    revoked_at: None,
                },
            ));
        });
        Ok(())
    }

    async fn session(&self, hash: &str) -> Result<Option<Session>, String> {
        Ok(self.with(|m| m.sessions.iter().find(|(h, _)| h == hash).map(|(_, s)| *s)))
    }

    async fn revoke_session(&self, hash: &str, now: DateTime<Utc>) -> Result<(), String> {
        self.with(|m| {
            for (h, s) in &mut m.sessions {
                if h == hash && s.revoked_at.is_none() {
                    s.revoked_at = Some(now);
                }
            }
        });
        Ok(())
    }

    async fn revoke_all_sessions(&self, now: DateTime<Utc>) -> Result<u64, String> {
        Ok(self.with(|m| {
            let mut n = 0;
            for (_, s) in &mut m.sessions {
                if s.revoked_at.is_none() && s.expires_at > now {
                    s.revoked_at = Some(now);
                    n += 1;
                }
            }
            n
        }))
    }

    async fn reset_account(&self, now: DateTime<Utc>) -> Result<bool, String> {
        Ok(self.with(|m| {
            let Some(a) = &mut m.account else {
                return false;
            };
            a.password_hash = None;
            a.totp_secret = None;
            a.failed_attempts = 0;
            a.locked_until = None;
            m.recovery.clear();
            for (_, s) in &mut m.sessions {
                if s.revoked_at.is_none() {
                    s.revoked_at = Some(now);
                }
            }
            for (_, c) in &mut m.codes {
                if c.used_at.is_none() && c.expires_at > now {
                    c.expires_at = now;
                }
            }
            true
        }))
    }

    async fn append_event(&self, e: &NewEvent) -> Result<(), String> {
        self.with(|m| m.events.push(e.clone()));
        Ok(())
    }
}
