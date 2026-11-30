//! La lógica del ingreso (#960, ADR 0014 §1): alta con código de un solo uso, ingreso con
//! contraseña + TOTP (o un código de recuperación), bloqueo tras fallos seguidos, sesiones y
//! reseteo. Todo pasa por [`AuthStore`] y deja un evento en el registro de auditoría.

use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};

use crate::config::{AuthConfig, BeforeEnrollment};
use crate::secret::{Key, grouped_code, normalize_code, session_token, sha256_hex};
use crate::store::{Account, AuthStore, EventKind, NewEvent, OWNER};
use crate::totp::{SECRET_BYTES, Totp, otpauth_uri, secret_base32};
use crate::{password, secret};

/// Grupos de 4 caracteres base32 del código de alta (5 grupos = 100 bits).
const ENROLL_GROUPS: usize = 5;
/// Grupos de cada código de recuperación (4 grupos = 80 bits).
const RECOVERY_GROUPS: usize = 4;
/// El dato asociado con el que se cifra el secreto TOTP (lo ata a su uso y a la cuenta).
const TOTP_AAD: &[u8] = b"cfds-auth/totp/v1/owner";

/// Por qué no se pudo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Email, contraseña o segundo factor incorrectos (no se dice cuál).
    Invalid,
    /// Demasiados fallos seguidos: bloqueado hasta esa hora.
    Locked { until: DateTime<Utc> },
    /// No hay cuenta activa (todavía no se hizo el alta, o se reseteó).
    NotEnrolled,
    /// Ya hay una cuenta activa: el alta no se repite (primero `auth_reset`).
    AlreadyEnrolled,
    /// El código de alta no existe, venció o ya se usó.
    InvalidEnrollCode,
    /// Un dato del pedido no sirve (el texto se puede mostrar).
    BadInput(String),
    /// Falta la clave o la base no responde (el texto va al log, no al navegador).
    Unavailable(String),
}

/// Una sesión nueva: el token va solo en la cookie; en la base, su SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

/// El pedido de ingreso: un segundo factor, el código TOTP o un código de recuperación.
#[derive(Debug, Clone, Default)]
pub struct LoginRequest<'a> {
    pub email: &'a str,
    pub password: &'a str,
    pub code: Option<&'a str>,
    pub recovery_code: Option<&'a str>,
}

/// El QR del alta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollStart {
    pub otpauth_uri: String,
    /// El mismo secreto en base32, para escribirlo a mano si no se puede escanear.
    pub secret: String,
    pub issuer: String,
    pub account: String,
}

/// El pedido que termina el alta.
#[derive(Debug, Clone, Default)]
pub struct EnrollFinish<'a> {
    pub code: &'a str,
    pub email: &'a str,
    pub password: &'a str,
    pub totp: &'a str,
}

/// El alta terminada: los códigos de recuperación (se muestran **una sola vez**) y la sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollDone {
    pub recovery_codes: Vec<String>,
    pub session: NewSession,
}

/// Qué decide el gateway con un pedido a una ruta protegida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// Nunca se hizo el alta y `before_enrollment = "open"`: pasa como hasta hoy.
    Open,
    /// Sesión válida hasta esa hora.
    Session(DateTime<Utc>),
    /// Sin sesión válida: 401.
    NoSession,
}

/// El estado para la pantalla de ingreso (`auth_status.v1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Hay una cuenta activa.
    pub enrolled: bool,
    /// La API pide sesión.
    pub required: bool,
    /// La sesión de este pedido, si es válida: hasta cuándo.
    pub session_expires_at: Option<DateTime<Utc>>,
}

/// El módulo: config, clave y tienda.
pub struct Auth<S> {
    pub store: S,
    pub cfg: AuthConfig,
    key: Result<Key, &'static str>,
    /// `true` desde que se sabe que la cuenta existe (no vuelve a `false`: ni un reseteo abre la
    /// API).
    ever_enrolled: AtomicBool,
}

fn event(at: DateTime<Utc>, kind: EventKind, detail: impl Into<String>) -> NewEvent {
    NewEvent {
        at,
        kind,
        detail: detail.into(),
    }
}

fn unavailable(e: String) -> AuthError {
    AuthError::Unavailable(e)
}

/// Un email con forma de email (no se manda nada: solo identifica la cuenta), en minúsculas.
fn normalize_email(email: &str) -> Option<String> {
    let e = email.trim().to_lowercase();
    let (user, domain) = e.split_once('@')?;
    let ok = (3..=254).contains(&e.len())
        && !user.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !e.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(e)
}

impl<S: AuthStore> Auth<S> {
    /// `key` es el valor de la variable `[auth] key_env` (`None` si no está).
    pub fn new(store: S, cfg: AuthConfig, key: Option<&str>) -> Self {
        let key = match key {
            Some(k) => Key::from_hex(k),
            None => Err("falta la variable de la clave"),
        };
        Self {
            store,
            cfg,
            key,
            ever_enrolled: AtomicBool::new(false),
        }
    }

    /// Por qué el ingreso está apagado, si lo está (falta la clave o no sirve).
    pub fn key_problem(&self) -> Option<&'static str> {
        self.key.as_ref().err().copied()
    }

    fn key(&self) -> Result<&Key, AuthError> {
        self.key
            .as_ref()
            .map_err(|e| AuthError::Unavailable(format!("{} ({})", e, self.cfg.key_env)))
    }

    fn totp(&self) -> Totp {
        Totp {
            digits: self.cfg.totp_digits,
            step_secs: self.cfg.totp_step_secs,
            skew_steps: self.cfg.totp_skew_steps,
        }
    }

    async fn audit(&self, e: NewEvent) -> Result<(), AuthError> {
        self.store.append_event(&e).await.map_err(unavailable)
    }

    /// `true` si la API pide sesión: `before_enrollment = "closed"` o la cuenta existe (aunque
    /// esté reseteada).
    pub async fn required(&self) -> Result<bool, AuthError> {
        if self.cfg.before_enrollment == BeforeEnrollment::Closed
            || self.ever_enrolled.load(Ordering::Relaxed)
        {
            return Ok(true);
        }
        let exists = self.store.account().await.map_err(unavailable)?.is_some();
        if exists {
            self.ever_enrolled.store(true, Ordering::Relaxed);
        }
        Ok(exists)
    }

    /// La sesión del token `token` (el valor de la cookie), si vale: vigente, no revocada y con
    /// la cuenta activa. Devuelve hasta cuándo.
    pub async fn session(
        &self,
        token: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, AuthError> {
        let Some(token) =
            token.filter(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return Ok(None);
        };
        let Some(s) = self
            .store
            .session(&sha256_hex(token))
            .await
            .map_err(unavailable)?
        else {
            return Ok(None);
        };
        if s.revoked_at.is_some() || s.expires_at <= now {
            return Ok(None);
        }
        let active = self
            .store
            .account()
            .await
            .map_err(unavailable)?
            .is_some_and(|a| a.active());
        Ok(active.then_some(s.expires_at))
    }

    /// Lo que decide el gateway con una ruta protegida.
    pub async fn gate(&self, token: Option<&str>, now: DateTime<Utc>) -> Result<Gate, AuthError> {
        if !self.required().await? {
            return Ok(Gate::Open);
        }
        Ok(match self.session(token, now).await? {
            Some(until) => Gate::Session(until),
            None => Gate::NoSession,
        })
    }

    /// El estado para la UI.
    pub async fn status(
        &self,
        token: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Status, AuthError> {
        let enrolled = self
            .store
            .account()
            .await
            .map_err(unavailable)?
            .is_some_and(|a| a.active());
        Ok(Status {
            enrolled,
            required: self.required().await?,
            session_expires_at: self.session(token, now).await?,
        })
    }

    async fn new_session(&self, now: DateTime<Utc>) -> Result<NewSession, AuthError> {
        let token = session_token().map_err(unavailable)?;
        let expires_at = now + self.cfg.session;
        self.store
            .create_session(&sha256_hex(&token), now, expires_at)
            .await
            .map_err(unavailable)?;
        Ok(NewSession { token, expires_at })
    }

    // ---------------------------------------------------------------- alta

    /// `auth_enroll` (solo en el Mac mini): un código de alta nuevo, de un solo uso y con
    /// vencimiento. Anula los anteriores. Falla si ya hay una cuenta activa.
    pub async fn issue_enroll_code(
        &self,
        now: DateTime<Utc>,
    ) -> Result<(String, DateTime<Utc>), AuthError> {
        if self
            .store
            .account()
            .await
            .map_err(unavailable)?
            .is_some_and(|a| a.active())
        {
            return Err(AuthError::AlreadyEnrolled);
        }
        let code = grouped_code(ENROLL_GROUPS).map_err(unavailable)?;
        let hash = sha256_hex(&normalize_code(&code).unwrap_or_default());
        let expires_at = now + self.cfg.enroll_code_ttl;
        self.store
            .put_enroll_code(&hash, now, expires_at)
            .await
            .map_err(unavailable)?;
        self.audit(event(
            now,
            EventKind::EnrollCodeIssued,
            "auth_enroll en el Mac mini",
        ))
        .await?;
        Ok((code, expires_at))
    }

    /// El código de alta, si sirve: existe, no se usó, no venció, y no hay cuenta activa.
    async fn valid_enroll_code(&self, code: &str, now: DateTime<Utc>) -> Result<String, AuthError> {
        if self
            .store
            .account()
            .await
            .map_err(unavailable)?
            .is_some_and(|a| a.active())
        {
            return Err(AuthError::AlreadyEnrolled);
        }
        let Some(norm) = normalize_code(code) else {
            self.audit(event(
                now,
                EventKind::EnrollFailed,
                "código de alta con formato inválido",
            ))
            .await?;
            return Err(AuthError::InvalidEnrollCode);
        };
        let hash = sha256_hex(&norm);
        let found = self.store.enroll_code(&hash).await.map_err(unavailable)?;
        let why = match &found {
            None => Some("código de alta inexistente"),
            Some(c) if c.used_at.is_some() => Some("código de alta ya usado"),
            Some(c) if c.expires_at <= now => Some("código de alta vencido"),
            Some(_) => None,
        };
        if let Some(why) = why {
            self.audit(event(now, EventKind::EnrollFailed, why)).await?;
            return Err(AuthError::InvalidEnrollCode);
        }
        Ok(hash)
    }

    /// Paso 1 del alta: con el código válido, un secreto TOTP nuevo para el QR. Se puede repetir
    /// (cada vez otro secreto: vale el último).
    pub async fn enroll_start(
        &self,
        code: &str,
        now: DateTime<Utc>,
    ) -> Result<EnrollStart, AuthError> {
        let key = self.key()?;
        let hash = self.valid_enroll_code(code, now).await?;
        let secret =
            zeroize::Zeroizing::new(secret::random_bytes::<SECRET_BYTES>().map_err(unavailable)?);
        let sealed = key.seal(secret.as_slice(), TOTP_AAD).map_err(unavailable)?;
        self.store
            .set_pending_totp(&hash, &sealed)
            .await
            .map_err(unavailable)?;
        self.audit(event(now, EventKind::EnrollStarted, "QR del TOTP generado"))
            .await?;
        Ok(EnrollStart {
            otpauth_uri: otpauth_uri(
                &self.totp(),
                &self.cfg.totp_issuer,
                &self.cfg.totp_account_label,
                secret.as_slice(),
            ),
            secret: secret_base32(secret.as_slice()),
            issuer: self.cfg.totp_issuer.clone(),
            account: self.cfg.totp_account_label.clone(),
        })
    }

    /// Paso 2 del alta: email, contraseña y el primer código de la app. Crea la cuenta, los
    /// códigos de recuperación y la sesión; el código de alta queda usado.
    pub async fn enroll_finish(
        &self,
        req: &EnrollFinish<'_>,
        now: DateTime<Utc>,
    ) -> Result<EnrollDone, AuthError> {
        let key = self.key()?;
        let hash = self.valid_enroll_code(req.code, now).await?;
        let email = normalize_email(req.email)
            .ok_or_else(|| AuthError::BadInput("el email no tiene un formato válido".into()))?;
        password::check_new(&self.cfg, req.password).map_err(AuthError::BadInput)?;
        let pending = self
            .store
            .enroll_code(&hash)
            .await
            .map_err(unavailable)?
            .and_then(|c| c.pending_totp)
            .ok_or_else(|| AuthError::BadInput("primero hay que generar el QR".into()))?;
        let secret = key
            .open(&pending, TOTP_AAD)
            .map_err(|e| unavailable(e.into()))?;
        let Some(step) = self.totp().verify(&secret, req.totp, now, 0) else {
            self.audit(event(
                now,
                EventKind::EnrollFailed,
                "código TOTP de confirmación incorrecto",
            ))
            .await?;
            return Err(AuthError::Invalid);
        };
        let password_hash = password::hash(&self.cfg, req.password).map_err(unavailable)?;
        let mut codes = Vec::with_capacity(self.cfg.recovery_codes);
        let mut hashes = Vec::with_capacity(self.cfg.recovery_codes);
        for _ in 0..self.cfg.recovery_codes {
            let c = grouped_code(RECOVERY_GROUPS).map_err(unavailable)?;
            hashes.push(sha256_hex(&normalize_code(&c).unwrap_or_default()));
            codes.push(c);
        }
        let account = Account {
            email,
            password_hash: Some(password_hash),
            totp_secret: Some(pending),
            // El código de confirmación ya no vale para ingresar.
            last_totp_step: step,
            failed_attempts: 0,
            locked_until: None,
            enrolled_at: now,
        };
        if !self
            .store
            .complete_enrollment(&hash, now, &account, &hashes)
            .await
            .map_err(unavailable)?
        {
            self.audit(event(
                now,
                EventKind::EnrollFailed,
                "código de alta usado en otro pedido",
            ))
            .await?;
            return Err(AuthError::InvalidEnrollCode);
        }
        self.ever_enrolled.store(true, Ordering::Relaxed);
        self.audit(event(
            now,
            EventKind::EnrollCompleted,
            format!(
                "cuenta {OWNER} con TOTP y {} códigos de recuperación",
                codes.len()
            ),
        ))
        .await?;
        let session = self.new_session(now).await?;
        Ok(EnrollDone {
            recovery_codes: codes,
            session,
        })
    }

    // ---------------------------------------------------------------- ingreso

    async fn fail(
        &self,
        account: &Account,
        now: DateTime<Utc>,
        why: &str,
    ) -> Result<AuthError, AuthError> {
        // Un bloqueo que ya venció empieza la cuenta de cero.
        let previous = if account.locked_until.is_some_and(|u| u <= now) {
            0
        } else {
            account.failed_attempts
        };
        let failures = previous.saturating_add(1);
        let locked_until = (failures >= self.cfg.max_failures).then(|| now + self.cfg.lock);
        self.store
            .set_failures(failures, locked_until)
            .await
            .map_err(unavailable)?;
        self.audit(event(
            now,
            EventKind::LoginFailed,
            format!("{why} (fallo {failures} de {})", self.cfg.max_failures),
        ))
        .await?;
        Ok(match locked_until {
            Some(until) => {
                self.audit(event(
                    now,
                    EventKind::Lockout,
                    format!("bloqueado hasta {}", until.to_rfc3339()),
                ))
                .await?;
                AuthError::Locked { until }
            }
            None => AuthError::Invalid,
        })
    }

    /// Ingreso: email + contraseña + (código TOTP o código de recuperación). Cualquier fallo
    /// cuenta para el bloqueo; con la cuenta bloqueada no se verifica nada.
    pub async fn login(
        &self,
        req: &LoginRequest<'_>,
        now: DateTime<Utc>,
    ) -> Result<NewSession, AuthError> {
        let key = self.key()?;
        let account = match self.store.account().await.map_err(unavailable)? {
            Some(a) if a.active() => a,
            _ => return Err(AuthError::NotEnrolled),
        };
        if let Some(until) = account.locked_until.filter(|u| *u > now) {
            self.audit(event(
                now,
                EventKind::LoginWhileLocked,
                "intento con la cuenta bloqueada",
            ))
            .await?;
            return Err(AuthError::Locked { until });
        }
        let second = match (req.code, req.recovery_code) {
            (Some(c), None) if !c.trim().is_empty() => Ok(c),
            (None, Some(r)) if !r.trim().is_empty() => Err(r),
            _ => {
                return Err(AuthError::BadInput(
                    "falta el código de la app o un código de recuperación (uno solo)".into(),
                ));
            }
        };
        let email_ok = normalize_email(req.email).is_some_and(|e| e == account.email);
        // La contraseña se verifica siempre (mismo tiempo con un email equivocado).
        let password_ok = account
            .password_hash
            .as_deref()
            .is_some_and(|h| password::verify(&self.cfg, h, req.password));
        if !(email_ok && password_ok) {
            let why = if email_ok {
                "contraseña incorrecta"
            } else {
                "email incorrecto"
            };
            return Err(self.fail(&account, now, why).await?);
        }
        // El segundo factor recién con la contraseña buena: así un intento sin contraseña no gasta
        // un código.
        match second {
            Ok(code) => {
                let sealed = account.totp_secret.as_deref().unwrap_or_default();
                let secret = key
                    .open(sealed, TOTP_AAD)
                    .map_err(|e| unavailable(e.into()))?;
                let step = self
                    .totp()
                    .verify(&secret, code, now, account.last_totp_step);
                let accepted = match step {
                    Some(s) => self.store.accept_totp_step(s).await.map_err(unavailable)?,
                    None => false,
                };
                if !accepted {
                    return Err(self
                        .fail(&account, now, "código TOTP incorrecto, vencido o ya usado")
                        .await?);
                }
            }
            Err(recovery) => {
                let used = match normalize_code(recovery) {
                    Some(n) => self
                        .store
                        .use_recovery_code(&sha256_hex(&n), now)
                        .await
                        .map_err(unavailable)?,
                    None => false,
                };
                if !used {
                    return Err(self
                        .fail(
                            &account,
                            now,
                            "código de recuperación incorrecto o ya usado",
                        )
                        .await?);
                }
                let left = self
                    .store
                    .unused_recovery_codes()
                    .await
                    .map_err(unavailable)?;
                self.audit(event(
                    now,
                    EventKind::RecoveryCodeUsed,
                    format!("quedan {left} códigos de recuperación"),
                ))
                .await?;
            }
        }
        self.store
            .set_failures(0, None)
            .await
            .map_err(unavailable)?;
        let session = self.new_session(now).await?;
        self.audit(event(now, EventKind::LoginOk, "sesión nueva"))
            .await?;
        Ok(session)
    }

    /// Cierra la sesión del token (si existe). No falla si ya no valía.
    pub async fn logout(&self, token: Option<&str>, now: DateTime<Utc>) -> Result<(), AuthError> {
        if let Some(t) = token.filter(|t| t.len() == 64) {
            self.store
                .revoke_session(&sha256_hex(t), now)
                .await
                .map_err(unavailable)?;
            self.audit(event(now, EventKind::Logout, "cerró la sesión"))
                .await?;
        }
        Ok(())
    }

    /// "Cerrar todas las sesiones": revoca todas, también la de este pedido.
    pub async fn logout_all(&self, now: DateTime<Utc>, by: &str) -> Result<u64, AuthError> {
        let n = self
            .store
            .revoke_all_sessions(now)
            .await
            .map_err(unavailable)?;
        self.audit(event(
            now,
            EventKind::LogoutAll,
            format!("{n} sesiones cerradas ({by})"),
        ))
        .await?;
        Ok(n)
    }

    /// `auth_reset` (solo en el Mac mini): borra contraseña, TOTP y códigos de recuperación,
    /// cierra todas las sesiones y devuelve un código de alta nuevo para volver a darse de alta.
    pub async fn reset(&self, now: DateTime<Utc>) -> Result<(String, DateTime<Utc>), AuthError> {
        if !self.store.reset_account(now).await.map_err(unavailable)? {
            return Err(AuthError::NotEnrolled);
        }
        self.audit(event(
            now,
            EventKind::Reset,
            "auth_reset en el Mac mini: contraseña, TOTP, códigos y sesiones borrados",
        ))
        .await?;
        self.issue_enroll_code(now).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_normalized() {
        assert_eq!(
            normalize_email(" Yo@Ejemplo.com ").as_deref(),
            Some("yo@ejemplo.com")
        );
        for bad in [
            "",
            "yo",
            "yo@",
            "@x.com",
            "yo@x",
            "yo@.com",
            "yo@x.com.",
            "y o@x.com",
            "a@b@c.com",
        ] {
            assert_eq!(normalize_email(bad), None, "{bad}");
        }
    }
}
