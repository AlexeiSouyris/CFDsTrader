-- Posiciones de buques tanque cerca de los pasos estrechos, de AISStream (ADR 0022 fase 2, #1016).
-- Columnas = las del contrato `vessel_position.v1`. Las escribe Python (`cfds_intel.chokepoints ais
-- --serve`), desde el permiso de AISStream registrado en el ADR 0022. Datos públicos de navegación.
-- Solo agregar: nunca se modifica. Lo único que borra es la retención de config/chokepoints.toml,
-- y solo si la transacción lo pide con `SET LOCAL cfds.vessel_retention = 'on'` y la fila es
-- de más de un día.
CREATE TABLE vessel_positions (
    mmsi          TEXT        NOT NULL CHECK (mmsi ~ '^[0-9]{9}$'),
    imo           INTEGER     NULL CHECK (imo IS NULL OR imo > 0),
    name          TEXT        NULL CHECK (name IS NULL OR length(name) BETWEEN 1 AND 40),
    ship_type     SMALLINT    NOT NULL CHECK (ship_type BETWEEN 80 AND 89),
    chokepoint_id TEXT        NOT NULL CHECK (chokepoint_id ~ '^chokepoint[0-9]{1,3}$'),
    lat           DOUBLE PRECISION NOT NULL CHECK (lat BETWEEN -90 AND 90),
    lon           DOUBLE PRECISION NOT NULL CHECK (lon BETWEEN -180 AND 180),
    sog           REAL        NULL CHECK (sog IS NULL OR sog BETWEEN 0 AND 102.2),
    cog           REAL        NULL CHECK (cog IS NULL OR (cog >= 0 AND cog < 360)),
    draught       REAL        NULL CHECK (draught IS NULL OR draught > 0),
    destination   TEXT        NULL CHECK (destination IS NULL OR length(destination) BETWEEN 1 AND 40),
    available_at  TIMESTAMPTZ NOT NULL,
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT vessel_positions_key UNIQUE (mmsi, available_at)
);

CREATE INDEX vessel_positions_recent ON vessel_positions (available_at DESC);

CREATE FUNCTION vessel_positions_guard() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE'
       AND current_setting('cfds.vessel_retention', true) = 'on'
       AND OLD.available_at < now() - interval '1 day' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'vessel_positions es de solo agregar: solo la retención borra filas viejas';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER vessel_positions_no_update_or_delete
    BEFORE UPDATE OR DELETE ON vessel_positions
    FOR EACH ROW EXECUTE FUNCTION vessel_positions_guard();
