-- Presencia diaria de buques por celda de 0,1° en las cajas de los pasos y de las rutas clave, de
-- Global Fishing Watch «AIS vessel presence» (ADR 0025 §1, #1106). Columnas = contrato
-- `chokepoint_presence_day.v1`. Las escribe Python (`cfds_intel.chokepoints gfw`); el gateway solo
-- lee.
--
-- Solo agregar: si GFW cambia un día, va una versión nueva de todas sus celdas con su propia
-- available_at. Lo único que borra es la retención de `[gfw] retention_days`, con la llave
-- `SET LOCAL cfds.gfw_retention = 'on'` y solo filas de más de 30 días. GFW publica con 72 a 96 h
-- de atraso: un día no se puede haber leído antes de que termine.
CREATE TABLE chokepoint_presence_days (
    zone_id       TEXT             NOT NULL CHECK (zone_id ~ '^[a-z][a-z0-9_]{0,39}$'),
    chokepoint_id TEXT             NULL
        CHECK (chokepoint_id IS NULL OR chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    date          DATE             NOT NULL,
    lat           DOUBLE PRECISION NOT NULL CHECK (lat BETWEEN -90 AND 90),
    lon           DOUBLE PRECISION NOT NULL CHECK (lon BETWEEN -180 AND 180),
    hours         REAL             NOT NULL CHECK (hours >= 0),
    vessels       INTEGER          NOT NULL CHECK (vessels >= 0),
    vessel_types  TEXT             NOT NULL
        CHECK (vessel_types ~ '^[a-z_]+(,[a-z_]+)*$' AND length(vessel_types) <= 200),
    dataset       TEXT             NOT NULL CHECK (length(dataset) BETWEEN 1 AND 100),
    available_at  TIMESTAMPTZ      NOT NULL,
    inserted_at   TIMESTAMPTZ      NOT NULL DEFAULT now(),
    CONSTRAINT chokepoint_presence_days_after_day
        CHECK (available_at >= (date + 1)::timestamp AT TIME ZONE 'UTC'),
    CONSTRAINT chokepoint_presence_days_chokepoint_is_zone
        CHECK (chokepoint_id IS NULL OR chokepoint_id = zone_id),
    CONSTRAINT chokepoint_presence_days_key UNIQUE (zone_id, date, lat, lon, available_at)
);

CREATE INDEX chokepoint_presence_days_by_day
    ON chokepoint_presence_days (zone_id, date, available_at DESC);

CREATE FUNCTION chokepoint_presence_days_guard() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('cfds.gfw_retention', true) = 'on'
       AND OLD.available_at < now() - interval '30 days' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'chokepoint_presence_days es de solo agregar: solo la retención borra filas viejas';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER chokepoint_presence_days_no_update_or_delete
    BEFORE UPDATE OR DELETE ON chokepoint_presence_days
    FOR EACH ROW EXECUTE FUNCTION chokepoint_presence_days_guard();
