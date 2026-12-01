-- Grados-día diarios de EE. UU. (HDD y CDD, ponderados por población) de NOAA CPC con la normal
-- de cada día del calendario (ADR 0027, #1128). Columnas = contrato `degree_day.v1`. Las escribe
-- Python (`cfds_intel.degree_days`); el gateway solo lee.
--
-- Solo agregar: los datos son preliminares; si NOAA cambia un día, va una fila nueva con su propia
-- available_at (la hora de nuestra lectura: NOAA no documenta la de publicación). Un día de EE. UU.
-- termina, a más tardar, a las 08:00 UTC del día siguiente (Pacífico): antes no se pudo leer.
CREATE TABLE degree_days (
    region         TEXT          NOT NULL CHECK (region ~ '^(CONUS|[1-9])$'),
    kind           TEXT          NOT NULL CHECK (kind IN ('hdd', 'cdd')),
    weights        TEXT          NOT NULL CHECK (weights = 'population'),
    date           DATE          NOT NULL,
    value          NUMERIC(8, 2) NOT NULL CHECK (value >= 0),
    normal         NUMERIC(8, 2) NOT NULL CHECK (normal >= 0),
    normals_period TEXT          NOT NULL CHECK (normals_period ~ '^[0-9]{4}-[0-9]{4}$'),
    available_at   TIMESTAMPTZ   NOT NULL,
    inserted_at    TIMESTAMPTZ   NOT NULL DEFAULT now(),
    CONSTRAINT degree_days_after_day
        CHECK (available_at >= ((date + 1)::timestamp + interval '8 hours') AT TIME ZONE 'UTC'),
    CONSTRAINT degree_days_key UNIQUE (region, kind, weights, date, available_at)
);

CREATE INDEX degree_days_by_day ON degree_days (region, kind, date, available_at DESC);

CREATE FUNCTION degree_days_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'degree_days es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER degree_days_no_update_or_delete
    BEFORE UPDATE OR DELETE ON degree_days
    FOR EACH ROW EXECUTE FUNCTION degree_days_append_only();
