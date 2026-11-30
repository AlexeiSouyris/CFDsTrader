-- Tránsitos diarios por paso estrecho de IMF PortWatch (ADR 0022, #996). Columnas = las del
-- contrato `chokepoint_transit_day.v1`. Las escribe Python (`cfds_intel.chokepoints`).
-- Solo agregar (trigger): una revisión de PortWatch es una fila nueva con su propia available_at.
-- Un backtest usa un día solo si available_at <= cierre de la vela; nunca desde `date`.
CREATE TABLE chokepoint_transit_days (
    chokepoint_id   TEXT        NOT NULL CHECK (chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    portname        TEXT        NOT NULL CHECK (length(portname) BETWEEN 1 AND 200),
    date            DATE        NOT NULL,
    n_tanker        INTEGER     NOT NULL CHECK (n_tanker >= 0),
    n_total         INTEGER     NOT NULL CHECK (n_total >= 0),
    capacity_tanker BIGINT      NOT NULL CHECK (capacity_tanker >= 0),
    available_at    TIMESTAMPTZ NOT NULL,
    source_url      TEXT        NOT NULL
        CHECK (source_url ~ '^https://' AND length(source_url) <= 500),
    inserted_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Un día no se puede leer antes de que termine.
    CONSTRAINT chokepoint_transit_days_after_day
        CHECK (available_at >= (date + 1)::timestamp AT TIME ZONE 'UTC'),
    CONSTRAINT chokepoint_transit_days_key UNIQUE (chokepoint_id, date, available_at)
);

CREATE INDEX chokepoint_transit_days_by_day
    ON chokepoint_transit_days (chokepoint_id, date, available_at DESC);

CREATE FUNCTION chokepoint_transit_days_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'chokepoint_transit_days es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER chokepoint_transit_days_no_update_or_delete
    BEFORE UPDATE OR DELETE ON chokepoint_transit_days
    FOR EACH ROW EXECUTE FUNCTION chokepoint_transit_days_append_only();
