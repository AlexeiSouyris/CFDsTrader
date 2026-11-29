-- GDELT 2.0: notas del GKG, eventos y registro de lotes (ADR 0020, #876). Columnas =
-- contracts/gdelt_article.v1, gdelt_event.v1 y gdelt_batch.v1. Fuente: The GDELT Project
-- (https://www.gdeltproject.org/). Las escribe Python (cfds_intel.gdelt). Es contexto: no suma al
-- puntaje. Tablas de SOLO AGREGAR: si GDELT vuelve a publicar un lote, lo ya guardado no cambia.
-- Nunca se guardan nombres de personas, citas, autores ni el texto de la nota (ADR 0020 §2.3).

-- Un lote de GDELT 2.0 sale cada 15 minutos, en punto.
CREATE FUNCTION gdelt_is_batch_time(ts TIMESTAMPTZ) RETURNS BOOLEAN AS $$
    SELECT extract(epoch FROM ts)::bigint % 900 = 0 AND extract(epoch FROM ts) = floor(extract(epoch FROM ts))
$$ LANGUAGE sql IMMUTABLE;

CREATE TABLE gdelt_articles (
    gkg_record_id TEXT        PRIMARY KEY CHECK (gkg_record_id ~ '^\d{14}-T?\d+$'),
    batch_at      TIMESTAMPTZ NOT NULL CHECK (gdelt_is_batch_time(batch_at)),
    available_at  TIMESTAMPTZ NOT NULL,
    retrieved_at  TIMESTAMPTZ NOT NULL,
    source_domain TEXT        NOT NULL CHECK (source_domain <> ''),
    url           TEXT        NOT NULL CHECK (url <> ''),
    title         TEXT        CHECK (title <> ''),
    translated    BOOLEAN     NOT NULL,
    themes        TEXT[]      NOT NULL CHECK (cardinality(themes) >= 1),
    countries     TEXT[]      NOT NULL,
    tone          NUMERIC     NOT NULL,
    tone_positive NUMERIC     NOT NULL,
    tone_negative NUMERIC     NOT NULL,
    tone_polarity NUMERIC     NOT NULL,
    word_count    INTEGER     NOT NULL CHECK (word_count >= 0),
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Sin mirar el futuro (ADR 0020 §3.2): nunca vale antes de la hora de su lote.
    CONSTRAINT gdelt_articles_available CHECK (available_at >= batch_at)
);

CREATE INDEX gdelt_articles_available_idx ON gdelt_articles (available_at);
CREATE INDEX gdelt_articles_themes_idx ON gdelt_articles USING gin (themes);

CREATE TABLE gdelt_events (
    global_event_id     BIGINT      PRIMARY KEY CHECK (global_event_id > 0),
    batch_at            TIMESTAMPTZ NOT NULL CHECK (gdelt_is_batch_time(batch_at)),
    available_at        TIMESTAMPTZ NOT NULL,
    retrieved_at        TIMESTAMPTZ NOT NULL,
    event_date          DATE        NOT NULL,
    event_code          TEXT        NOT NULL CHECK (event_code ~ '^\d{2,4}$'),
    event_base_code     TEXT        NOT NULL CHECK (event_base_code ~ '^\d{2,4}$'),
    event_root_code     TEXT        NOT NULL CHECK (event_root_code ~ '^\d{2,4}$'),
    quad_class          SMALLINT    NOT NULL CHECK (quad_class BETWEEN 1 AND 4),
    goldstein_scale     NUMERIC     NOT NULL,
    num_mentions        INTEGER     NOT NULL CHECK (num_mentions >= 0),
    num_sources         INTEGER     NOT NULL CHECK (num_sources >= 0),
    num_articles        INTEGER     NOT NULL CHECK (num_articles >= 0),
    avg_tone            NUMERIC     NOT NULL,
    actor1_country_code TEXT,
    actor1_type1_code   TEXT,
    actor2_country_code TEXT,
    actor2_type1_code   TEXT,
    action_country_code TEXT        CHECK (action_country_code ~ '^[A-Z]{2}$'),
    source_url          TEXT        NOT NULL CHECK (source_url <> ''),
    inserted_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT gdelt_events_available CHECK (available_at >= batch_at)
);

CREATE INDEX gdelt_events_available_idx ON gdelt_events (available_at);

-- Cada intento de leer un archivo de un lote, salga bien o no: registro de huecos (§3.6).
CREATE TABLE gdelt_batches (
    batch_at      TIMESTAMPTZ NOT NULL CHECK (gdelt_is_batch_time(batch_at)),
    file_kind     TEXT        NOT NULL CHECK (file_kind IN ('export', 'gkg')),
    url           TEXT        NOT NULL CHECK (url ~ '^https://'),
    expected_size BIGINT      CHECK (expected_size >= 0),
    expected_md5  TEXT        CHECK (expected_md5 ~ '^[0-9a-f]{32}$'),
    last_modified TIMESTAMPTZ,
    retrieved_at  TIMESTAMPTZ NOT NULL,
    available_at  TIMESTAMPTZ,
    status        TEXT        NOT NULL
        CHECK (status IN ('ok', 'missing', 'md5_mismatch', 'invalid', 'blocked', 'error')),
    http_status   SMALLINT    CHECK (http_status BETWEEN 100 AND 599),
    rows_read     INTEGER     NOT NULL CHECK (rows_read >= 0),
    rows_saved    INTEGER     NOT NULL CHECK (rows_saved >= 0 AND rows_saved <= rows_read),
    detail        TEXT        CHECK (length(detail) <= 300),
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT gdelt_batches_key PRIMARY KEY (batch_at, file_kind, retrieved_at),
    CONSTRAINT gdelt_batches_ok_available
        CHECK ((status = 'ok') = (available_at IS NOT NULL)),
    CONSTRAINT gdelt_batches_available CHECK (available_at IS NULL OR available_at >= batch_at)
);

CREATE FUNCTION gdelt_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% es de solo agregar: no se modifica ni se borra', TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER gdelt_articles_no_update_or_delete
    BEFORE UPDATE OR DELETE ON gdelt_articles
    FOR EACH ROW EXECUTE FUNCTION gdelt_append_only();
CREATE TRIGGER gdelt_events_no_update_or_delete
    BEFORE UPDATE OR DELETE ON gdelt_events
    FOR EACH ROW EXECUTE FUNCTION gdelt_append_only();
CREATE TRIGGER gdelt_batches_no_update_or_delete
    BEFORE UPDATE OR DELETE ON gdelt_batches
    FOR EACH ROW EXECUTE FUNCTION gdelt_append_only();
