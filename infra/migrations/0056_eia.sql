-- Inventarios y producción semanales de energía de la EIA (ADR 0021, #877). Columnas = las de los
-- contratos `eia_release.v1` y `eia_weekly_value.v1`. Las escribe Python (`cfds_intel.energy`).
-- Las dos son de solo agregar (trigger), como `official_releases` y `release_actuals`.

-- Calendario: una fila por publicación conocida de cada informe (ADR 0021 §3.1). Un cambio de
-- hora es una fila nueva ('rescheduled'); una publicación fuera de calendario, 'out_of_cycle'.
CREATE TABLE eia_releases (
    report       TEXT        NOT NULL CHECK (report IN ('wpsr', 'wngsr')),
    period_end   DATE        NOT NULL CHECK (extract(isodow FROM period_end) = 5),
    status       TEXT        NOT NULL CHECK (status IN ('scheduled', 'rescheduled', 'out_of_cycle')),
    scheduled_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ NOT NULL,
    time_rule    TEXT        NOT NULL CHECK (time_rule IN (
        'schedule_standard', 'schedule_page', 'release_page',
        'archive_date_standard', 'archive_date_end_of_day'
    )),
    source_url   TEXT        NOT NULL
        CHECK (source_url ~ '^https://' AND length(source_url) <= 500),
    inserted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Ningún informe sale antes de que termine su semana.
    CONSTRAINT eia_releases_after_period CHECK (scheduled_at > period_end::timestamp AT TIME ZONE 'UTC'),
    CONSTRAINT eia_releases_key UNIQUE (report, period_end, status, scheduled_at)
);

CREATE INDEX eia_releases_by_report ON eia_releases (report, period_end, published_at);

CREATE FUNCTION eia_releases_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'eia_releases es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER eia_releases_no_update_or_delete
    BEFORE UPDATE OR DELETE ON eia_releases
    FOR EACH ROW EXECUTE FUNCTION eia_releases_append_only();

-- Valores semanales (ADR 0021 §3.3). `released_at` NULL = sin hora documentada: se muestra, pero
-- no entra a ningún backtest. `source_url` nunca lleva la clave de la API.
CREATE TABLE eia_weekly_values (
    series_id    TEXT        NOT NULL CHECK (series_id ~ '^(PET|NG)\.[A-Z0-9_]{1,40}\.W$'),
    period_end   DATE        NOT NULL CHECK (extract(isodow FROM period_end) = 5),
    value        NUMERIC     NOT NULL,
    unit         TEXT        NOT NULL
        CHECK (unit IN ('thousand_barrels', 'thousand_barrels_per_day', 'percent', 'bcf')),
    vintage      TEXT        NOT NULL CHECK (vintage IN ('first', 'revised')),
    released_at  TIMESTAMPTZ NULL,
    retrieved_at TIMESTAMPTZ NOT NULL,
    source_url   TEXT        NOT NULL CHECK (
        source_url ~ '^https://' AND length(source_url) <= 500 AND source_url !~* 'api_key'
    ),
    inserted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Anti look-ahead: no se lee antes de que salga.
    CONSTRAINT eia_weekly_values_retrieved_after_release
        CHECK (released_at IS NULL OR retrieved_at >= released_at),
    -- Un primer dato siempre tiene su publicación.
    CONSTRAINT eia_weekly_values_first_has_release
        CHECK (vintage <> 'first' OR released_at IS NOT NULL),
    CONSTRAINT eia_weekly_values_key UNIQUE (series_id, period_end, vintage, value)
);

CREATE UNIQUE INDEX eia_weekly_values_one_first
    ON eia_weekly_values (series_id, period_end) WHERE vintage = 'first';

CREATE INDEX eia_weekly_values_by_series ON eia_weekly_values (series_id, period_end, retrieved_at);

CREATE FUNCTION eia_weekly_values_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'eia_weekly_values es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER eia_weekly_values_no_update_or_delete
    BEFORE UPDATE OR DELETE ON eia_weekly_values
    FOR EACH ROW EXECUTE FUNCTION eia_weekly_values_append_only();
