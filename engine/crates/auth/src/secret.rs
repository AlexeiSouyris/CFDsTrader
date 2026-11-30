//! Azar, hashes y cifrado del módulo.
//!
//! - Todo el azar sale del sistema operativo (`getrandom`).
//! - Tokens de sesión, códigos de alta y códigos de recuperación tienen 80 bits o más de azar: se
//!   guardan como SHA-256 (un hash lento no agrega nada con tanto azar; la contraseña sí usa
//!   Argon2id, ver [`crate::password`]).
//! - El secreto TOTP se guarda cifrado con XChaCha20-Poly1305 y la clave de `.env`
//!   (`[auth] key_env`). El nonce es al azar (24 bytes) y va delante del texto cifrado.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use data_encoding::BASE32_NOPAD;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// `n` bytes al azar del sistema operativo.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|e| format!("sin azar del sistema: {e}"))?;
    Ok(buf)
}

/// Hexadecimal en minúsculas.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 en hexadecimal: lo que se guarda de un token o un código.
pub fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// Un token de sesión: 32 bytes al azar en hexadecimal (256 bits).
pub fn session_token() -> Result<String, String> {
    Ok(hex(&random_bytes::<32>()?))
}

/// Un código legible en grupos de 4 (`ABCD-EFGH-…`) con `groups × 20` bits de azar, en base32
/// (sin 0/1/8/9 que se confundan: el alfabeto de RFC 4648 es A–Z y 2–7).
pub fn grouped_code(groups: usize) -> Result<String, String> {
    // 5 bytes = 8 caracteres base32 = dos grupos.
    let mut chars = String::new();
    while chars.len() < groups * 4 {
        chars.push_str(&BASE32_NOPAD.encode(&random_bytes::<5>()?));
    }
    Ok(chars
        .as_bytes()
        .chunks(4)
        .take(groups)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-"))
}

/// Un código tal como lo escribe una persona, normalizado para compararlo: sin espacios ni
/// guiones, en mayúsculas. `None` si tiene otra cosa o es demasiado largo.
pub fn normalize_code(input: &str) -> Option<String> {
    if input.len() > 64 {
        return None;
    }
    let s: String = input
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (!s.is_empty() && s.chars().all(|c| matches!(c, 'A'..='Z' | '2'..='7'))).then_some(s)
}

/// La clave de cifrado del secreto TOTP (32 bytes), leída de `.env`.
pub struct Key(Zeroizing<[u8; 32]>);

impl Key {
    /// Lee la clave: 64 caracteres hexadecimales. `Err` dice qué falta sin mostrar el valor.
    pub fn from_hex(text: &str) -> Result<Self, &'static str> {
        let t = text.trim();
        if t.len() != 64 {
            return Err("la clave tiene que tener 64 caracteres hexadecimales (32 bytes)");
        }
        let mut out = Zeroizing::new([0u8; 32]);
        for (i, pair) in t.as_bytes().chunks(2).enumerate() {
            let s = std::str::from_utf8(pair).map_err(|_| "la clave no es hexadecimal")?;
            out[i] = u8::from_str_radix(s, 16).map_err(|_| "la clave no es hexadecimal")?;
        }
        if out.iter().all(|b| *b == 0) {
            return Err("la clave no puede ser todo ceros");
        }
        Ok(Self(out))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        // 32 bytes siempre: no falla.
        XChaCha20Poly1305::new_from_slice(self.0.as_slice()).expect("clave de 32 bytes")
    }

    /// Cifra `plain` con `aad` (dato asociado: ata el texto cifrado a su uso). Devuelve
    /// `nonce (24 bytes) || texto cifrado con su etiqueta`.
    pub fn seal(&self, plain: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
        let nonce_bytes = random_bytes::<24>()?;
        let nonce = XNonce::from(nonce_bytes);
        let ct = self
            .cipher()
            .encrypt(&nonce, Payload { msg: plain, aad })
            .map_err(|_| "no se pudo cifrar".to_owned())?;
        let mut out = nonce_bytes.to_vec();
        out.extend_from_slice(&ct);
        Ok(out)
    }

    /// Descifra lo que escribió [`Key::seal`]. `Err` si la clave no es la misma o el dato cambió.
    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, &'static str> {
        if sealed.len() < 24 + 16 {
            return Err("dato cifrado demasiado corto");
        }
        let (n, ct) = sealed.split_at(24);
        let mut nonce_bytes = [0u8; 24];
        nonce_bytes.copy_from_slice(n);
        self.cipher()
            .decrypt(&XNonce::from(nonce_bytes), Payload { msg: ct, aad })
            .map(Zeroizing::new)
            .map_err(|_| "no se pudo descifrar (¿cambió la clave?)")
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn seal_and_open_round_trip_and_detect_tampering() {
        let key = Key::from_hex(K).unwrap();
        let sealed = key.seal(b"secreto", b"totp:owner").unwrap();
        assert_eq!(
            key.open(&sealed, b"totp:owner").unwrap().as_slice(),
            b"secreto"
        );
        // Otro uso (aad), otra clave o un byte cambiado: no abre.
        assert!(key.open(&sealed, b"otro").is_err());
        let other = Key::from_hex(&K.replace("1f", "ff")).unwrap();
        assert!(other.open(&sealed, b"totp:owner").is_err());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(key.open(&bad, b"totp:owner").is_err());
        // Cada vez un nonce nuevo.
        assert_ne!(sealed, key.seal(b"secreto", b"totp:owner").unwrap());
    }

    #[test]
    fn the_key_is_validated() {
        assert!(Key::from_hex("abc").is_err());
        assert!(Key::from_hex(&"zz".repeat(32)).is_err());
        assert!(Key::from_hex(&"00".repeat(32)).is_err());
        assert!(Key::from_hex(K).is_ok());
        assert_eq!(format!("{:?}", Key::from_hex(K).unwrap()), "Key(…)");
    }

    #[test]
    fn codes_are_grouped_random_and_normalized() {
        let a = grouped_code(4).unwrap();
        assert_eq!(a.len(), 19);
        assert_eq!(a.split('-').count(), 4);
        assert_ne!(a, grouped_code(4).unwrap());
        let n = normalize_code(&a.to_lowercase().replace('-', " ")).unwrap();
        assert_eq!(n, a.replace('-', ""));
        assert_eq!(normalize_code("abcd-0000"), None);
        assert_eq!(normalize_code(""), None);
        assert_eq!(normalize_code(&"A".repeat(65)), None);
    }

    #[test]
    fn tokens_are_256_bits_hex() {
        let t = session_token().unwrap();
        assert_eq!(t.len(), 64);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(sha256_hex("abc").len(), 64);
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
