-- Buques de AISStream de todas las categorías, en los pasos estrechos y en rutas clave (ADR 0022
-- fase 2, #1032). Reemplaza a `vessel_positions` (0063, solo buques tanque en los pasos): esa tabla
-- queda congelada con sus filas, que se copian acá. Columnas = contratos `ais_position.v1`,
-- `ais_vessel_static.v1` y `chokepoint_ais_status.v1`. Las escribe Python
-- (`cfds_intel.chokepoints ais --serve`); el gateway solo lee.
--
-- Solo agregar. Lo único que borra es la retención o el submuestreo de config/chokepoints.toml, y
-- solo si la transacción lo pide con `SET LOCAL cfds.ais_retention = 'on'` y la fila es de más de
-- un día.

-- Una posición por buque cada `sample_minutes` como mucho (después se submuestrea).
CREATE TABLE ais_positions (
    mmsi          TEXT        NOT NULL CHECK (mmsi ~ '^[0-9]{9}$'),
    ship_type     SMALLINT    NOT NULL CHECK (ship_type BETWEEN 0 AND 99),
    zone_id       TEXT        NOT NULL CHECK (zone_id ~ '^[a-z][a-z0-9_]{0,39}$'),
    chokepoint_id TEXT        NULL CHECK (chokepoint_id IS NULL OR chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    lat           DOUBLE PRECISION NOT NULL CHECK (lat BETWEEN -90 AND 90),
    lon           DOUBLE PRECISION NOT NULL CHECK (lon BETWEEN -180 AND 180),
    sog           REAL        NULL CHECK (sog IS NULL OR sog BETWEEN 0 AND 102.2),
    cog           REAL        NULL CHECK (cog IS NULL OR (cog >= 0 AND cog < 360)),
    heading       SMALLINT    NULL CHECK (heading IS NULL OR heading BETWEEN 0 AND 359),
    nav_status    SMALLINT    NULL CHECK (nav_status IS NULL OR nav_status BETWEEN 0 AND 15),
    available_at  TIMESTAMPTZ NOT NULL,
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ais_positions_key UNIQUE (mmsi, available_at),
    CONSTRAINT ais_positions_chokepoint_is_zone CHECK (chokepoint_id IS NULL OR chokepoint_id = zone_id)
);

CREATE INDEX ais_positions_recent ON ais_positions (available_at DESC);
CREATE INDEX ais_positions_chokepoint ON ais_positions (chokepoint_id, available_at)
    WHERE chokepoint_id IS NOT NULL;

-- Datos estáticos declarados (ShipStaticData) con la categoría que les dio Python. Una fila nueva
-- solo cuando algo cambia.
CREATE TABLE ais_vessel_statics (
    mmsi         TEXT        NOT NULL CHECK (mmsi ~ '^[0-9]{9}$'),
    imo          INTEGER     NULL CHECK (imo IS NULL OR imo > 0),
    name         TEXT        NULL CHECK (name IS NULL OR length(name) BETWEEN 1 AND 40),
    ship_type    SMALLINT    NOT NULL CHECK (ship_type BETWEEN 0 AND 99),
    length_m     REAL        NULL CHECK (length_m IS NULL OR (length_m > 0 AND length_m <= 1022)),
    beam_m       REAL        NULL CHECK (beam_m IS NULL OR (beam_m > 0 AND beam_m <= 252)),
    draught      REAL        NULL CHECK (draught IS NULL OR draught > 0),
    destination  TEXT        NULL CHECK (destination IS NULL OR length(destination) BETWEEN 1 AND 40),
    eta          TIMESTAMPTZ NULL,
    category     TEXT        NOT NULL CHECK (category IN (
                     'tanker_crude', 'tanker_product', 'tanker', 'gas_lng', 'gas_lpg',
                     'container_ulcv', 'container', 'bulk', 'general_cargo', 'cargo', 'other')),
    confidence   TEXT        NOT NULL CHECK (confidence IN ('alta', 'media', 'baja')),
    basis        TEXT        NOT NULL CHECK (length(basis) BETWEEN 1 AND 200),
    available_at TIMESTAMPTZ NOT NULL,
    inserted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ais_vessel_statics_key UNIQUE (mmsi, available_at)
);

-- Estado de cada paso según el AIS en vivo frente a su propia línea base.
CREATE TABLE chokepoint_ais_status (
    chokepoint_id        TEXT        NOT NULL CHECK (chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    computed_at          TIMESTAMPTZ NOT NULL,
    window_hours         SMALLINT    NOT NULL CHECK (window_hours BETWEEN 1 AND 72),
    n_recent             INTEGER     NOT NULL CHECK (n_recent >= 0),
    baseline_windows     SMALLINT    NOT NULL CHECK (baseline_windows >= 0),
    baseline_median      REAL        NULL CHECK (baseline_median IS NULL OR baseline_median >= 0),
    baseline_min         INTEGER     NULL CHECK (baseline_min IS NULL OR baseline_min >= 0),
    baseline_max         INTEGER     NULL CHECK (baseline_max IS NULL OR baseline_max >= 0),
    share_as_low         REAL        NULL CHECK (share_as_low IS NULL OR share_as_low BETWEEN 0 AND 1),
    ratio                REAL        NULL CHECK (ratio IS NULL OR ratio >= 0),
    coverage             REAL        NOT NULL CHECK (coverage BETWEEN 0 AND 1),
    state                TEXT        NOT NULL CHECK (state IN ('normal', 'reducido', 'casi_cerrado', 'sin_datos')),
    reason               TEXT        NULL CHECK (reason IS NULL OR length(reason) BETWEEN 1 AND 200),
    feed_last_message_at TIMESTAMPTZ NULL,
    feed_down_since      TIMESTAMPTZ NULL,
    CONSTRAINT chokepoint_ais_status_key UNIQUE (chokepoint_id, computed_at)
);

CREATE INDEX chokepoint_ais_status_recent ON chokepoint_ais_status (computed_at DESC);

CREATE FUNCTION ais_tables_guard() RETURNS trigger AS $$
DECLARE
    at TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('cfds.ais_retention', true) = 'on' THEN
        IF TG_TABLE_NAME = 'chokepoint_ais_status' THEN
            at := OLD.computed_at;
        ELSE
            at := OLD.available_at;
        END IF;
        IF at < now() - interval '1 day' THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% es de solo agregar: solo la retención borra filas viejas', TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ais_positions_no_update_or_delete
    BEFORE UPDATE OR DELETE ON ais_positions
    FOR EACH ROW EXECUTE FUNCTION ais_tables_guard();
CREATE TRIGGER ais_vessel_statics_no_update_or_delete
    BEFORE UPDATE OR DELETE ON ais_vessel_statics
    FOR EACH ROW EXECUTE FUNCTION ais_tables_guard();
CREATE TRIGGER chokepoint_ais_status_no_update_or_delete
    BEFORE UPDATE OR DELETE ON chokepoint_ais_status
    FOR EACH ROW EXECUTE FUNCTION ais_tables_guard();

-- Lo guardado hasta ahora (buques tanque en los pasos) pasa a las tablas nuevas. La categoría de
-- esas filas viejas es solo «buque tanque» (tipo 80 a 89): no se tenían eslora ni manga.
INSERT INTO ais_positions
    (mmsi, ship_type, zone_id, chokepoint_id, lat, lon, sog, cog, available_at, inserted_at)
SELECT mmsi, ship_type, chokepoint_id, chokepoint_id, lat, lon, sog, cog, available_at, inserted_at
FROM vessel_positions;

INSERT INTO ais_vessel_statics
    (mmsi, imo, name, ship_type, draught, destination, category, confidence, basis, available_at,
     inserted_at)
SELECT DISTINCT ON (mmsi)
    mmsi, imo, name, ship_type, draught, destination, 'tanker', 'alta',
    'tipo AIS ' || ship_type || ' (buque tanque); copiado de vessel_positions', available_at,
    inserted_at
FROM vessel_positions
ORDER BY mmsi, available_at;
