//! TOTP (RFC 6238) sobre HOTP (RFC 4226): HMAC-SHA1, códigos de 6 dígitos cada 30 s, que es lo
//! que entienden todas las apps de autenticación (Google Authenticator, Microsoft Authenticator,
//! 1Password, Bitwarden, Aegis, Raivo…).
//!
//! Un código ya aceptado no se acepta de nuevo: quien llama guarda el último paso aceptado y
//! [`verify`] solo acepta pasos posteriores.

use chrono::{DateTime, Utc};
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use subtle::ConstantTimeEq;

/// Bytes del secreto (160 bits, lo que recomienda RFC 4226 §4).
pub const SECRET_BYTES: usize = 20;

/// Los parámetros del TOTP (`[totp]` de `config/auth.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Totp {
    pub digits: u32,
    pub step_secs: u32,
    pub skew_steps: u32,
}

/// HOTP (RFC 4226 §5.3): el código del contador `counter`.
pub fn hotp(secret: &[u8], counter: u64, digits: u32) -> u32 {
    let mut mac =
        <Hmac<Sha1> as KeyInit>::new_from_slice(secret).expect("HMAC acepta cualquier clave");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let offset = usize::from(h[h.len() - 1] & 0x0f);
    let bin = (u32::from(h[offset]) & 0x7f) << 24
        | u32::from(h[offset + 1]) << 16
        | u32::from(h[offset + 2]) << 8
        | u32::from(h[offset + 3]);
    bin % 10u32.pow(digits)
}

impl Totp {
    /// El paso de tiempo de `now` (segundos Unix / 30). Antes de 1970 no hay pasos: 0.
    pub fn step(&self, now: DateTime<Utc>) -> i64 {
        now.timestamp().max(0) / i64::from(self.step_secs)
    }

    /// El código del paso `step`, con sus ceros a la izquierda.
    pub fn code_at(&self, secret: &[u8], step: i64) -> String {
        let n = hotp(secret, u64::try_from(step).unwrap_or(0), self.digits);
        format!("{n:0width$}", width = self.digits as usize)
    }

    /// Verifica `code` contra el paso de `now` ± `skew_steps`. Devuelve el paso que coincide, solo
    /// si es **posterior** a `last_accepted` (un código ya usado, o uno más viejo, no vale). `None`
    /// si el formato no es el de `digits` dígitos o no coincide ningún paso permitido.
    pub fn verify(
        &self,
        secret: &[u8],
        code: &str,
        now: DateTime<Utc>,
        last_accepted: i64,
    ) -> Option<i64> {
        let code = code.trim();
        if code.len() != self.digits as usize || !code.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let center = self.step(now);
        let skew = i64::from(self.skew_steps);
        let mut found = None;
        // Se recorren todos los pasos de la ventana (sin cortar antes) y se compara en tiempo
        // constante.
        for step in center - skew..=center + skew {
            if step < 0 {
                continue;
            }
            let ok: bool = self
                .code_at(secret, step)
                .as_bytes()
                .ct_eq(code.as_bytes())
                .into();
            if ok && step > last_accepted && found.is_none() {
                found = Some(step);
            }
        }
        found
    }
}

/// El secreto en base32 sin relleno, como lo pide la URI `otpauth://` y como se escribe a mano.
pub fn secret_base32(secret: &[u8]) -> String {
    BASE32_NOPAD.encode(secret)
}

fn percent(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// La URI `otpauth://totp/…` que se dibuja como QR (formato "Key Uri Format" de Google
/// Authenticator, que adoptaron las demás apps).
pub fn otpauth_uri(t: &Totp, issuer: &str, account: &str, secret: &[u8]) -> String {
    format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits={}&period={}",
        percent(issuer),
        percent(account),
        secret_base32(secret),
        percent(issuer),
        t.digits,
        t.step_secs
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El secreto de los vectores de RFC 6238 (apéndice B) para SHA-1.
    const RFC: &[u8] = b"12345678901234567890";

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(secs, 0).unwrap()
    }

    const T: Totp = Totp {
        digits: 6,
        step_secs: 30,
        skew_steps: 1,
    };

    #[test]
    fn matches_the_rfc_6238_vectors() {
        // RFC 6238 apéndice B (SHA-1, 8 dígitos): los 6 últimos son el código de 6 dígitos.
        for (secs, eight) in [
            (59, "94287082"),
            (1_111_111_109, "07081804"),
            (1_111_111_111, "14050471"),
            (1_234_567_890, "89005924"),
            (2_000_000_000, "69279037"),
            (20_000_000_000, "65353130"),
        ] {
            let t8 = Totp { digits: 8, ..T };
            assert_eq!(t8.code_at(RFC, t8.step(at(secs))), eight, "{secs}");
            assert_eq!(T.code_at(RFC, T.step(at(secs))), &eight[2..], "{secs}");
        }
        // RFC 4226 apéndice D.
        assert_eq!(hotp(RFC, 0, 6), 755_224);
        assert_eq!(hotp(RFC, 9, 6), 520_489);
    }

    #[test]
    fn accepts_one_step_of_skew_and_no_more() {
        let now = at(1_234_567_890);
        let s = T.step(now);
        for d in [-1, 0, 1] {
            assert_eq!(T.verify(RFC, &T.code_at(RFC, s + d), now, 0), Some(s + d));
        }
        for d in [-2, 2, 10] {
            assert_eq!(T.verify(RFC, &T.code_at(RFC, s + d), now, 0), None, "{d}");
        }
    }

    #[test]
    fn a_used_or_older_code_is_rejected() {
        let now = at(1_234_567_890);
        let s = T.step(now);
        let code = T.code_at(RFC, s);
        assert_eq!(T.verify(RFC, &code, now, s - 1), Some(s));
        // Reusar el mismo código (mismo paso) o uno anterior al aceptado.
        assert_eq!(T.verify(RFC, &code, now, s), None);
        assert_eq!(T.verify(RFC, &T.code_at(RFC, s - 1), now, s), None);
        // El siguiente sí.
        assert_eq!(T.verify(RFC, &T.code_at(RFC, s + 1), now, s), Some(s + 1));
    }

    #[test]
    fn the_format_is_checked() {
        let now = at(1_234_567_890);
        for bad in ["", "12345", "1234567", "12a456", "۱۲۳۴۵۶"] {
            assert_eq!(T.verify(RFC, bad, now, 0), None, "{bad}");
        }
    }

    #[test]
    fn the_uri_has_the_secret_and_parameters() {
        let uri = otpauth_uri(&T, "CFDsTrader", "dueño", RFC);
        assert_eq!(
            uri,
            "otpauth://totp/CFDsTrader:due%C3%B1o?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=CFDsTrader&algorithm=SHA1&digits=6&period=30"
        );
    }
}
