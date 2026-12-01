---
modulo: auth
ruta: `engine/crates/auth` (crate `cfds-auth`)
lenguaje: Rust
estado: en curso (#960)
resumen: Cuenta del dueño con contraseña Argon2id y TOTP obligatorio, códigos de recuperación, bloqueo, sesiones y registro de auditoría.
---

# auth

## Responsabilidad (única)

- El ingreso a la app (ADR 0014 §1, aprobado por el dueño el 30-11-2026): **una sola cuenta, la del dueño** (`member_id = 'owner'`). Las cuentas de los demás miembros, los roles, las votaciones y el push del ADR 0014 no están aprobados y no se construyen.
- Contraseña con **Argon2id** (crate `argon2`, formato PHC; memoria, pasadas e hilos en `config/auth.toml`).
- **TOTP obligatorio** (RFC 6238, HMAC-SHA1, 6 dígitos, 30 s, ±1 paso). Un código ya aceptado no vale de nuevo (se guarda el último paso aceptado, con una actualización condicional). El secreto se guarda **cifrado** con XChaCha20-Poly1305 (crate `chacha20poly1305`) y la clave de `.env` (`[auth] key_env`, `CFDS_AUTH_KEY`).
- **10 códigos de recuperación** de un solo uso, guardados como SHA-256 (80 bits de azar cada uno).
- **Bloqueo** tras 5 fallos seguidos (contraseña o segundo factor) durante 15 minutos; con la cuenta bloqueada no se verifica nada. Valores en `config/auth.toml` `[lockout]`.
- **Sesiones** de 7 días (`[session] days`): token opaco de 256 bits, guardado como SHA-256; cerrar una sesión y cerrar todas.
- **Alta** con un código de un solo uso (100 bits, vence a los `[enroll] code_minutes`) que imprime el comando `auth_enroll` en el Mac mini; la UI muestra el QR del TOTP y los códigos de recuperación una sola vez. **Reseteo** con `auth_reset` (solo en el Mac mini): borra contraseña, TOTP y códigos, cierra las sesiones e imprime un código de alta nuevo. `infra/scripts/auth.sh enroll|reset` carga el `.env` y migra antes.
- **Registro de auditoría** de solo agregar (`member_auth_events`, `contracts/auth_event.v1`), sin secretos.
- Tablas de la migración `0060_auth.sql`: `members`, `member_enroll_codes`, `member_recovery_codes`, `member_sessions`, `member_auth_events`.
- No sabe de HTTP: las rutas y la guarda de sesión están en el gateway (`cfds_gateway::auth`).

## Estado

- Ingreso del dueño (#960): backend (este crate, migración, contratos `auth_status.v1`, `auth_login.v1`, `auth_enroll.v1`, `auth_error.v1`, `auth_event.v1` y rutas del gateway). Guía: `docs/guides/login-2fa.md`.
- Pendiente (no aprobado): cuentas de otros miembros, roles, TOTP fresco para votar y passkeys (ADR 0014).
