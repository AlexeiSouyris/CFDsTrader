-- Eventos de conflicto de GDELT por paso estrecho (ADR 0022, #997). Columnas = las del contrato
-- `chokepoint_conflict_count.v1`. Las escribe Python (`cfds_intel.chokepoints conflict`) leyendo
-- gdelt_events. "Cerca" = país del hecho entre los ribereños del paso: gdelt_events no tiene
-- coordenadas. Solo agregar (trigger). Es contexto, no suma al puntaje.
CREATE TABLE chokepoint_conflict_counts (
    chokepoint_id TEXT        NOT NULL CHECK (chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    computed_at   TIMESTAMPTZ NOT NULL,
    window_days   INTEGER     NOT NULL CHECK (window_days BETWEEN 1 AND 90),
    countries     TEXT[]      NOT NULL CHECK (cardinality(countries) >= 1),
    quad_classes  SMALLINT[]  NOT NULL
        CHECK (cardinality(quad_classes) >= 1 AND quad_classes <@ ARRAY[3, 4]::SMALLINT[]),
    n_events      INTEGER     NOT NULL CHECK (n_events >= 0),
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chokepoint_conflict_counts_key UNIQUE (chokepoint_id, computed_at, window_days)
);

CREATE INDEX chokepoint_conflict_counts_latest
    ON chokepoint_conflict_counts (chokepoint_id, computed_at DESC);

CREATE FUNCTION chokepoint_conflict_counts_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'chokepoint_conflict_counts es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER chokepoint_conflict_counts_no_update_or_delete
    BEFORE UPDATE OR DELETE ON chokepoint_conflict_counts
    FOR EACH ROW EXECUTE FUNCTION chokepoint_conflict_counts_append_only();
