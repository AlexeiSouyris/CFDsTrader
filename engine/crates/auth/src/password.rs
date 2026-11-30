//! Contraseñas con Argon2id (crate `argon2`, RustCrypto), guardadas en formato PHC
//! (`$argon2id$v=19$m=…,t=…,p=…$sal$hash`). La sal es al azar en cada hash.

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};

use crate::config::AuthConfig;

fn hasher(cfg: &AuthConfig) -> Result<Argon2<'static>, String> {
    let params = Params::new(
        cfg.argon2_memory_kib,
        cfg.argon2_iterations,
        cfg.argon2_parallelism,
        None,
    )
    .map_err(|e| format!("argon2: {e}"))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Por qué no se acepta una contraseña nueva.
pub fn check_new(cfg: &AuthConfig, password: &str) -> Result<(), String> {
    let n = password.chars().count();
    if n < cfg.password_min_chars {
        return Err(format!(
            "la contraseña tiene que tener al menos {} caracteres",
            cfg.password_min_chars
        ));
    }
    if n > cfg.password_max_chars {
        return Err(format!(
            "la contraseña puede tener hasta {} caracteres",
            cfg.password_max_chars
        ));
    }
    if password.chars().any(char::is_control) {
        return Err("la contraseña no puede tener caracteres de control".into());
    }
    Ok(())
}

/// El hash PHC de `password`.
pub fn hash(cfg: &AuthConfig, password: &str) -> Result<String, String> {
    hasher(cfg)?
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| format!("argon2: {e}"))
}

/// `true` si `password` es la del hash. Los parámetros salen del hash guardado. Una contraseña
/// más larga que el máximo no se verifica (Argon2 con un texto enorme es caro).
pub fn verify(cfg: &AuthConfig, phc: &str, password: &str) -> bool {
    if password.chars().count() > cfg.password_max_chars {
        return false;
    }
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    hasher(cfg).is_ok_and(|h| h.verify_password(password.as_bytes(), &parsed).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> AuthConfig {
        AuthConfig::from_toml(include_str!("../../../../config/auth.toml")).unwrap()
    }

    #[test]
    fn hashes_with_argon2id_and_verifies() {
        let c = cfg();
        let h = hash(&c, "una contraseña larga").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{h}");
        assert!(verify(&c, &h, "una contraseña larga"));
        assert!(!verify(&c, &h, "una contraseña largA"));
        assert!(!verify(&c, "no es un hash", "una contraseña larga"));
        // Sal nueva cada vez.
        assert_ne!(h, hash(&c, "una contraseña larga").unwrap());
    }

    #[test]
    fn new_passwords_are_checked() {
        let c = cfg();
        assert!(check_new(&c, "corta").is_err());
        assert!(check_new(&c, &"x".repeat(129)).is_err());
        assert!(check_new(&c, "doce\ncaracteres").is_err());
        assert!(check_new(&c, "doce letras!").is_ok());
    }
}
