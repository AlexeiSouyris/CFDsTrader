-- Fuente de cada fila AIS (ADR 0025, #1105). AISStream se apaga el 31-12-2026 y la fuente pasa a
-- ser intercambiable (`[ais] source` en config/chokepoints.toml). Cada posición, dato estático y
-- estado de paso guarda de qué fuente salió, para no mezclar la línea base de dos fuentes con
-- cobertura distinta. Lo guardado hasta hoy es de AISStream (valor por omisión). Columnas =
-- campo opcional `source` de `ais_position.v1`, `ais_vessel_static.v1` y
-- `chokepoint_ais_status.v1`.
--
-- Agregar una columna con valor por omisión no dispara los triggers de solo agregar.

ALTER TABLE ais_positions
    ADD COLUMN source TEXT NOT NULL DEFAULT 'aisstream'
        CHECK (source IN ('aisstream', 'datalastic', 'myshiptracking'));

ALTER TABLE ais_vessel_statics
    ADD COLUMN source TEXT NOT NULL DEFAULT 'aisstream'
        CHECK (source IN ('aisstream', 'datalastic', 'myshiptracking'));

ALTER TABLE chokepoint_ais_status
    ADD COLUMN source TEXT NOT NULL DEFAULT 'aisstream'
        CHECK (source IN ('aisstream', 'datalastic', 'myshiptracking'));

-- El estado de un paso se calcula con las posiciones de una sola fuente.
CREATE INDEX ais_positions_source_chokepoint ON ais_positions (source, chokepoint_id, available_at)
    WHERE chokepoint_id IS NOT NULL;
