-- Esquema de la nube (Supabase, plan gratis) para la sincronización Mac mini -> nube
-- (ADR 0019 fase 3b, #962). Se aplica A MANO, una vez, desde el SQL Editor del proyecto
-- (docs/guides/supabase-sync.md). Se puede volver a correr: no borra datos.
--
-- Reglas:
-- - Solo las columnas que sube el sincronizador (config/cloud_sync.toml), más owner_id (el
--   usuario de Auth del dueño) y synced_at. Ninguna tabla con precios licenciados, credenciales,
--   órdenes, broker o riesgo.
-- - RLS en cada tabla, que niega todo por defecto. anon no ve nada. authenticated solo LEE sus
--   filas (owner_id = auth.uid()). Nadie escribe desde el navegador.
-- - El sincronizador entra con su propio rol, cfds_sync (sin login hasta que el dueño le ponga
--   contraseña): puede insertar y leer en estas tablas, y borrar solo en GDELT (ventana reciente).
--   No puede actualizar nada.

BEGIN;

-- Rol del sincronizador: se crea sin login. El dueño le pone contraseña a mano (guía, paso 5).
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cfds_sync') THEN
        CREATE ROLE cfds_sync NOLOGIN NOINHERIT;
    END IF;
END
$$;
GRANT USAGE ON SCHEMA public TO cfds_sync;

-- --- Progreso de la Academia -----------------------------------------------------------------
-- Sin replay (exam_result.v1 trae niveles con precios): solo replay_passed.
CREATE TABLE IF NOT EXISTS public.academy_events (
    owner_id        UUID        NOT NULL,
    seq             BIGINT      NOT NULL,
    member_id       TEXT        NOT NULL,
    kind            TEXT        NOT NULL,
    lesson_id       TEXT,
    tool_id         TEXT,
    action          TEXT,
    quiz            JSONB,
    replay_passed   BOOLEAN,
    catalog_version TEXT        NOT NULL,
    recorded_at     TIMESTAMPTZ NOT NULL,
    inserted_at     TIMESTAMPTZ NOT NULL,
    synced_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (seq)
);

-- --- Diario y notas (sin cifrar por decisión del dueño, 30-11-2026) --------------------------
CREATE TABLE IF NOT EXISTS public.journal_notes (
    owner_id       UUID        NOT NULL,
    id             TEXT        NOT NULL,
    followed_plan  TEXT        NOT NULL,
    what_happened  TEXT        NOT NULL,
    what_to_change TEXT        NOT NULL,
    written_at     TIMESTAMPTZ NOT NULL,
    synced_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (id)
);

-- --- Resultados de backtest (métricas agregadas) ---------------------------------------------
CREATE TABLE IF NOT EXISTS public.backtest_runs (
    owner_id       UUID        NOT NULL,
    run_id         TEXT        NOT NULL,
    instruments    JSONB       NOT NULL,
    timeframe      TEXT        NOT NULL,
    from_at        TIMESTAMPTZ NOT NULL,
    to_at          TIMESTAMPTZ NOT NULL,
    config_sha256  TEXT        NOT NULL,
    initial_equity NUMERIC     NOT NULL,
    costs          JSONB       NOT NULL,
    metrics        JSONB       NOT NULL,
    started_at     TIMESTAMPTZ NOT NULL,
    finished_at    TIMESTAMPTZ NOT NULL,
    inserted_at    TIMESTAMPTZ NOT NULL,
    synced_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id)
);

-- --- Noticias y energía (públicas: Fed, BCE, EIA, GDELT) -------------------------------------
CREATE TABLE IF NOT EXISTS public.news_items (
    owner_id     UUID        NOT NULL,
    source       TEXT        NOT NULL,
    feed         TEXT        NOT NULL,
    item_id      TEXT        NOT NULL,
    title        TEXT        NOT NULL,
    url          TEXT        NOT NULL,
    published_at TIMESTAMPTZ NOT NULL,
    retrieved_at TIMESTAMPTZ NOT NULL,
    inserted_at  TIMESTAMPTZ NOT NULL,
    synced_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (source, item_id)
);

CREATE TABLE IF NOT EXISTS public.eia_releases (
    owner_id     UUID        NOT NULL,
    report       TEXT        NOT NULL,
    period_end   DATE        NOT NULL,
    status       TEXT        NOT NULL,
    scheduled_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ NOT NULL,
    time_rule    TEXT        NOT NULL,
    source_url   TEXT        NOT NULL,
    inserted_at  TIMESTAMPTZ NOT NULL,
    synced_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (report, period_end, status, scheduled_at)
);

CREATE TABLE IF NOT EXISTS public.eia_weekly_values (
    owner_id     UUID        NOT NULL,
    series_id    TEXT        NOT NULL,
    period_end   DATE        NOT NULL,
    value        NUMERIC     NOT NULL,
    unit         TEXT        NOT NULL,
    vintage      TEXT        NOT NULL,
    released_at  TIMESTAMPTZ,
    retrieved_at TIMESTAMPTZ NOT NULL,
    source_url   TEXT        NOT NULL,
    inserted_at  TIMESTAMPTZ NOT NULL,
    synced_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (series_id, period_end, vintage, value)
);

CREATE TABLE IF NOT EXISTS public.gdelt_articles (
    owner_id      UUID        NOT NULL,
    gkg_record_id TEXT        NOT NULL,
    batch_at      TIMESTAMPTZ NOT NULL,
    available_at  TIMESTAMPTZ NOT NULL,
    retrieved_at  TIMESTAMPTZ NOT NULL,
    source_domain TEXT        NOT NULL,
    url           TEXT        NOT NULL,
    title         TEXT,
    translated    BOOLEAN     NOT NULL,
    themes        TEXT[]      NOT NULL,
    countries     TEXT[]      NOT NULL,
    tone          NUMERIC     NOT NULL,
    tone_positive NUMERIC     NOT NULL,
    tone_negative NUMERIC     NOT NULL,
    tone_polarity NUMERIC     NOT NULL,
    word_count    INTEGER     NOT NULL,
    inserted_at   TIMESTAMPTZ NOT NULL,
    synced_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (gkg_record_id)
);
CREATE INDEX IF NOT EXISTS gdelt_articles_available_idx ON public.gdelt_articles (available_at);

CREATE TABLE IF NOT EXISTS public.gdelt_events (
    owner_id            UUID        NOT NULL,
    global_event_id     BIGINT      NOT NULL,
    batch_at            TIMESTAMPTZ NOT NULL,
    available_at        TIMESTAMPTZ NOT NULL,
    retrieved_at        TIMESTAMPTZ NOT NULL,
    event_date          DATE        NOT NULL,
    event_code          TEXT        NOT NULL,
    event_base_code     TEXT        NOT NULL,
    event_root_code     TEXT        NOT NULL,
    quad_class          SMALLINT    NOT NULL,
    goldstein_scale     NUMERIC     NOT NULL,
    num_mentions        INTEGER     NOT NULL,
    num_sources         INTEGER     NOT NULL,
    num_articles        INTEGER     NOT NULL,
    avg_tone            NUMERIC     NOT NULL,
    actor1_country_code TEXT,
    actor1_type1_code   TEXT,
    actor2_country_code TEXT,
    actor2_type1_code   TEXT,
    action_country_code TEXT,
    source_url          TEXT        NOT NULL,
    inserted_at         TIMESTAMPTZ NOT NULL,
    synced_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (global_event_id)
);
CREATE INDEX IF NOT EXISTS gdelt_events_available_idx ON public.gdelt_events (available_at);

-- --- Auditoría: una fila por tabla y corrida, de solo agregar (cloud_sync_run.v1) ------------
CREATE TABLE IF NOT EXISTS public.cloud_sync_log (
    owner_id    UUID        NOT NULL,
    run_id      UUID        NOT NULL,
    table_name  TEXT        NOT NULL,
    rows_read   INTEGER     NOT NULL CHECK (rows_read >= 0),
    rows_pruned INTEGER     NOT NULL CHECK (rows_pruned >= 0),
    started_at  TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ NOT NULL,
    origin      TEXT        NOT NULL CHECK (origin = 'mac-mini'),
    synced_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id, table_name)
);

-- --- Permisos y RLS (igual en cada tabla) ----------------------------------------------------
DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'academy_events', 'journal_notes', 'backtest_runs', 'news_items', 'eia_releases',
        'eia_weekly_values', 'gdelt_articles', 'gdelt_events', 'cloud_sync_log'
    ] LOOP
        -- Supabase da todos los permisos a anon y authenticated en las tablas nuevas de public:
        -- se sacan y se devuelve solo lo justo.
        EXECUTE format('REVOKE ALL ON public.%I FROM PUBLIC, anon, authenticated, cfds_sync', t);
        EXECUTE format('GRANT SELECT ON public.%I TO authenticated', t);
        EXECUTE format('GRANT SELECT, INSERT ON public.%I TO cfds_sync', t);
        EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('CREATE INDEX IF NOT EXISTS %I ON public.%I (owner_id)', t || '_owner_idx', t);

        -- Lectura del dueño, desde la UI online: solo sus filas.
        EXECUTE format('DROP POLICY IF EXISTS owner_reads ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY owner_reads ON public.%I FOR SELECT TO authenticated '
            'USING (owner_id = (SELECT auth.uid()))', t);

        -- El sincronizador: lee e inserta (los permisos de arriba limitan qué puede hacer).
        EXECUTE format('DROP POLICY IF EXISTS sync_reads ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY sync_reads ON public.%I FOR SELECT TO cfds_sync USING (true)', t);
        EXECUTE format('DROP POLICY IF EXISTS sync_inserts ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY sync_inserts ON public.%I FOR INSERT TO cfds_sync WITH CHECK (true)', t);
    END LOOP;

    -- GDELT: solo una ventana reciente (config/cloud_sync.toml window_days). El sincronizador
    -- borra lo que queda fuera de ella; en ninguna otra tabla puede borrar.
    FOREACH t IN ARRAY ARRAY['gdelt_articles', 'gdelt_events'] LOOP
        EXECUTE format('GRANT DELETE ON public.%I TO cfds_sync', t);
        EXECUTE format('DROP POLICY IF EXISTS sync_prunes ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY sync_prunes ON public.%I FOR DELETE TO cfds_sync USING (true)', t);
    END LOOP;
END
$$;

COMMIT;
