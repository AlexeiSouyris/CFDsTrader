//! `config/auth.toml`, validada al arrancar (CLAUDE.md §5b: nada hardcodeado).

use chrono::TimeDelta;
use serde::Deserialize;

/// Qué hace el gateway mientras nunca se dio de alta la cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeforeEnrollment {
    /// Como hasta hoy: la API responde sin sesión (solo en la tailnet).
    Open,
    /// La API pide sesión desde ya.
    Closed,
}

/// `config/auth.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfig {
    pub key_env: String,
    pub before_enrollment: BeforeEnrollment,
    pub password_min_chars: usize,
    pub password_max_chars: usize,
    pub argon2_memory_kib: u32,
    pub argon2_iterations: u32,
    pub argon2_parallelism: u32,
    pub totp_digits: u32,
    pub totp_step_secs: u32,
    pub totp_skew_steps: u32,
    pub totp_issuer: String,
    pub totp_account_label: String,
    pub max_failures: u32,
    pub lock: TimeDelta,
    pub rate_per_minute: usize,
    pub session: TimeDelta,
    pub cookie: String,
    pub enroll_code_ttl: TimeDelta,
    pub recovery_codes: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    auth: RawAuth,
    password: RawPassword,
    totp: RawTotp,
    lockout: RawLockout,
    rate: RawRate,
    session: RawSession,
    enroll: RawEnroll,
    recovery: RawRecovery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAuth {
    key_env: String,
    before_enrollment: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPassword {
    min_chars: usize,
    max_chars: usize,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTotp {
    digits: u32,
    step_secs: u32,
    skew_steps: u32,
    issuer: String,
    account_label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLockout {
    max_failures: u32,
    lock_minutes: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRate {
    per_minute: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSession {
    days: u32,
    cookie: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEnroll {
    code_minutes: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecovery {
    codes: usize,
}

fn label_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=40).contains(&n) && !s.contains(':') && !s.chars().any(char::is_control)
}

impl AuthConfig {
    /// Lee y valida `config/auth.toml`.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| format!("auth.toml: {e}"))?;
        let key_env = raw.auth.key_env;
        if key_env.is_empty()
            || !key_env
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err("auth.key_env: nombre de variable en MAYÚSCULAS".into());
        }
        let before_enrollment = match raw.auth.before_enrollment.as_str() {
            "open" => BeforeEnrollment::Open,
            "closed" => BeforeEnrollment::Closed,
            other => {
                return Err(format!(
                    "auth.before_enrollment: \"open\" o \"closed\", no {other:?}"
                ));
            }
        };
        let p = raw.password;
        if !(12..=64).contains(&p.min_chars) {
            return Err("password.min_chars: de 12 a 64".into());
        }
        if !(p.min_chars..=1024).contains(&p.max_chars) {
            return Err("password.max_chars: de min_chars a 1024".into());
        }
        // OWASP: Argon2id con al menos 19 MiB y 2 pasadas.
        if !(19_456..=1_048_576).contains(&p.memory_kib) {
            return Err("password.memory_kib: de 19456 a 1048576".into());
        }
        if !(2..=10).contains(&p.iterations) {
            return Err("password.iterations: de 2 a 10".into());
        }
        if !(1..=8).contains(&p.parallelism) {
            return Err("password.parallelism: de 1 a 8".into());
        }
        let t = raw.totp;
        if t.digits != 6 {
            return Err("totp.digits: 6 (lo que leen las apps de autenticación)".into());
        }
        if t.step_secs != 30 {
            return Err("totp.step_secs: 30 (RFC 6238; las apps no admiten otro)".into());
        }
        if t.skew_steps > 2 {
            return Err("totp.skew_steps: de 0 a 2".into());
        }
        if !label_ok(&t.issuer) || !label_ok(&t.account_label) {
            return Err("totp.issuer y totp.account_label: de 1 a 40 caracteres, sin ':'".into());
        }
        let l = raw.lockout;
        if !(3..=20).contains(&l.max_failures) {
            return Err("lockout.max_failures: de 3 a 20".into());
        }
        if !(1..=1440).contains(&l.lock_minutes) {
            return Err("lockout.lock_minutes: de 1 a 1440".into());
        }
        if !(1..=120).contains(&raw.rate.per_minute) {
            return Err("rate.per_minute: de 1 a 120".into());
        }
        let s = raw.session;
        if !(1..=30).contains(&s.days) {
            return Err("session.days: de 1 a 30".into());
        }
        if s.cookie.is_empty()
            || s.cookie.len() > 32
            || !s
                .cookie
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err("session.cookie: letras, números y _ (hasta 32)".into());
        }
        if !(1..=1440).contains(&raw.enroll.code_minutes) {
            return Err("enroll.code_minutes: de 1 a 1440".into());
        }
        if !(5..=20).contains(&raw.recovery.codes) {
            return Err("recovery.codes: de 5 a 20".into());
        }
        Ok(Self {
            key_env,
            before_enrollment,
            password_min_chars: p.min_chars,
            password_max_chars: p.max_chars,
            argon2_memory_kib: p.memory_kib,
            argon2_iterations: p.iterations,
            argon2_parallelism: p.parallelism,
            totp_digits: t.digits,
            totp_step_secs: t.step_secs,
            totp_skew_steps: t.skew_steps,
            totp_issuer: t.issuer,
            totp_account_label: t.account_label,
            max_failures: l.max_failures,
            lock: TimeDelta::minutes(i64::from(l.lock_minutes)),
            rate_per_minute: raw.rate.per_minute,
            session: TimeDelta::days(i64::from(s.days)),
            cookie: s.cookie,
            enroll_code_ttl: TimeDelta::minutes(i64::from(raw.enroll.code_minutes)),
            recovery_codes: raw.recovery.codes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = include_str!("../../../../config/auth.toml");

    #[test]
    fn reads_the_repo_config() {
        let c = AuthConfig::from_toml(REPO).unwrap();
        assert_eq!(c.key_env, "CFDS_AUTH_KEY");
        assert_eq!(c.before_enrollment, BeforeEnrollment::Open);
        assert_eq!(c.max_failures, 5);
        assert_eq!(c.session, TimeDelta::days(7));
        assert_eq!(c.recovery_codes, 10);
        assert_eq!(c.totp_digits, 6);
        assert_eq!(c.totp_skew_steps, 1);
    }

    #[test]
    fn rejects_weak_or_unknown_values() {
        for (from, to) in [
            ("min_chars = 12", "min_chars = 6"),
            ("memory_kib = 19456", "memory_kib = 1024"),
            ("iterations = 2", "iterations = 1"),
            ("digits = 6", "digits = 8"),
            ("max_failures = 5", "max_failures = 100"),
            ("days = 7", "days = 365"),
            (
                "before_enrollment = \"open\"",
                "before_enrollment = \"maybe\"",
            ),
            ("codes = 10", "codes = 2"),
            ("cookie = \"cfds_session\"", "cookie = \"a;b\""),
            ("[rate]", "[rate]\nextra = 1"),
        ] {
            assert!(REPO.contains(from), "{from}");
            let bad = REPO.replace(from, to);
            assert!(AuthConfig::from_toml(&bad).is_err(), "{to}");
        }
    }
}
