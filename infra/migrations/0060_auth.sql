-- Ingreso con contraseña y verificación en dos pasos (#960, ADR 0014 §1, aprobado por el dueño el
-- 30-11-2026). Módulo engine/crates/auth (cfds-auth). Una sola cuenta: la del dueño ('owner', el
-- mismo member_id que la Academia). Contrato del registro: contracts/auth_event.v1.
-- (0059 es de tradingview_alerts, #944.)
--
-- Nunca se guarda un secreto en claro:
-- - la contraseña, como hash Argon2id (formato PHC);
-- - el secreto TOTP, cifrado con XChaCha20-Poly1305 y la clave de .env (CFDS_AUTH_KEY);
-- - los tokens de sesión y los códigos (alta y recuperación), como SHA-256 en hexadecimal.
--
-- Escribe el gateway (en transacciones que se declaran de escritura: su sesión es de solo lectura)
-- y los comandos auth_enroll y auth_reset del Mac mini.

CREATE TABLE members (
    member_id       TEXT        PRIMARY KEY CHECK (member_id = 'owner'),
    email           TEXT        NOT NULL CHECK (length(email) BETWEEN 3 AND 254 AND email = lower(email)),
    -- NULL los dos después de auth_reset (la cuenta existe, pero no puede ingresar).
    password_hash   TEXT        CHECK (password_hash IS NULL OR password_hash LIKE '$argon2id$%'),
    -- nonce (24 bytes) || texto cifrado con su etiqueta.
    totp_secret_enc BYTEA       CHECK (totp_secret_enc IS NULL OR length(totp_secret_enc) > 40),
    -- El último paso TOTP aceptado: un código ya usado no vale de nuevo.
    last_totp_step  BIGINT      NOT NULL DEFAULT 0,
    failed_attempts INTEGER     NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
    locked_until    TIMESTAMPTZ,
    enrolled_at     TIMESTAMPTZ NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((password_hash IS NULL) = (totp_secret_enc IS NULL))
);

-- Códigos de alta que imprime auth_enroll: un solo uso y con vencimiento.
CREATE TABLE member_enroll_codes (
    code_hash        TEXT        PRIMARY KEY CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    created_at       TIMESTAMPTZ NOT NULL,
    expires_at       TIMESTAMPTZ NOT NULL,
    used_at          TIMESTAMPTZ,
    -- El secreto TOTP del QR (cifrado), hasta que se confirma el alta.
    pending_totp_enc BYTEA
);

-- Códigos de recuperación: un solo uso. Un alta nueva borra los anteriores.
CREATE TABLE member_recovery_codes (
    code_hash  TEXT        PRIMARY KEY CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    member_id  TEXT        NOT NULL REFERENCES members (member_id),
    created_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ
);

CREATE TABLE member_sessions (
    token_hash TEXT        PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    member_id  TEXT        NOT NULL REFERENCES members (member_id),
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL CHECK (expires_at > created_at),
    revoked_at TIMESTAMPTZ
);

CREATE INDEX member_sessions_live_idx ON member_sessions (member_id) WHERE revoked_at IS NULL;

-- Registro de auditoría (auth_event.v1). SOLO AGREGAR: el trigger no deja modificar ni borrar.
-- `detail` nunca lleva secretos.
CREATE TABLE member_auth_events (
    seq         BIGSERIAL   PRIMARY KEY,
    at          TIMESTAMPTZ NOT NULL,
    member_id   TEXT        NOT NULL DEFAULT 'owner',
    kind        TEXT        NOT NULL CHECK (kind IN (
                    'enroll_code_issued', 'enroll_started', 'enroll_failed', 'enroll_completed',
                    'login_ok', 'login_failed', 'login_while_locked', 'lockout',
                    'recovery_code_used', 'logout', 'logout_all', 'reset')),
    detail      TEXT        NOT NULL CHECK (length(detail) <= 300),
    inserted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX member_auth_events_at_idx ON member_auth_events (at DESC, seq DESC);

CREATE FUNCTION member_auth_events_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'member_auth_events es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER member_auth_events_no_update_or_delete
    BEFORE UPDATE OR DELETE ON member_auth_events
    FOR EACH ROW EXECUTE FUNCTION member_auth_events_append_only();
