-- Buques tanque: carga estimada, posible almacenamiento flotante y sanciones (#1048).
-- Columnas = contratos `tanker_estimate.v1` y `sanctioned_vessel.v1`. Las escribe Python
-- (`cfds_intel.tankers`); el gateway solo lee. La carga es una estimación por calado, no una
-- medición. La lista de sanciones es la SDN de OFAC (ADR 0024, propuesta: apagada por config).
--
-- Solo agregar. Lo único que borra es la retención de config/tankers.toml, y solo si la
-- transacción lo pide con `SET LOCAL cfds.tanker_retention = 'on'` y la fila es de más de un día.

CREATE TABLE tanker_estimates (
    mmsi              TEXT        NOT NULL CHECK (mmsi ~ '^[0-9]{9}$'),
    computed_at       TIMESTAMPTZ NOT NULL,
    imo               INTEGER     NULL CHECK (imo IS NULL OR imo > 0),
    name              TEXT        NULL CHECK (name IS NULL OR length(name) BETWEEN 1 AND 40),
    category          TEXT        NOT NULL CHECK (category IN ('tanker_crude', 'tanker_product', 'tanker')),
    lat               DOUBLE PRECISION NOT NULL CHECK (lat BETWEEN -90 AND 90),
    lon               DOUBLE PRECISION NOT NULL CHECK (lon BETWEEN -180 AND 180),
    zone_id           TEXT        NOT NULL CHECK (zone_id ~ '^[a-z][a-z0-9_]{0,39}$'),
    position_at       TIMESTAMPTZ NOT NULL,
    draught           REAL        NULL CHECK (draught IS NULL OR draught > 0),
    load_state        TEXT        NOT NULL CHECK (load_state IN ('laden', 'partly_laden', 'ballast', 'unknown')),
    reason            TEXT        NULL CHECK (reason IS NULL OR length(reason) BETWEEN 1 AND 200),
    warning           TEXT        NULL CHECK (warning IS NULL OR length(warning) BETWEEN 1 AND 200),
    size_class        TEXT        NULL CHECK (size_class IS NULL OR length(size_class) BETWEEN 1 AND 40),
    deadweight_t      REAL        NULL CHECK (deadweight_t IS NULL OR deadweight_t > 0),
    load_fraction     REAL        NULL CHECK (load_fraction IS NULL OR load_fraction BETWEEN 0 AND 1),
    cargo_t           REAL        NULL CHECK (cargo_t IS NULL OR cargo_t >= 0),
    barrels_low       REAL        NULL CHECK (barrels_low IS NULL OR barrels_low >= 0),
    barrels_high      REAL        NULL CHECK (barrels_high IS NULL OR barrels_high >= 0),
    basis             TEXT        NULL CHECK (basis IS NULL OR basis IN ('class', 'history')),
    stationary_since  TIMESTAMPTZ NULL,
    floating_storage  BOOLEAN     NOT NULL,
    sanction_list_at  TIMESTAMPTZ NULL,
    sanction_name     TEXT        NULL CHECK (sanction_name IS NULL OR length(sanction_name) BETWEEN 1 AND 200),
    sanction_programs TEXT        NULL CHECK (sanction_programs IS NULL OR length(sanction_programs) BETWEEN 1 AND 200),
    inserted_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT tanker_estimates_key UNIQUE (mmsi, computed_at),
    CONSTRAINT tanker_estimates_no_future CHECK (position_at <= computed_at),
    CONSTRAINT tanker_estimates_sanction_pair CHECK ((sanction_list_at IS NULL) = (sanction_name IS NULL))
);

CREATE INDEX tanker_estimates_recent ON tanker_estimates (computed_at DESC);

-- Filas de buques de la lista SDN de OFAC, una tanda por publicación de la lista.
CREATE TABLE sanctioned_vessels (
    list_source  TEXT        NOT NULL CHECK (list_source IN ('ofac_sdn')),
    available_at TIMESTAMPTZ NOT NULL,
    retrieved_at TIMESTAMPTZ NOT NULL,
    ent_num      INTEGER     NOT NULL CHECK (ent_num > 0),
    name         TEXT        NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    programs     TEXT        NOT NULL CHECK (length(programs) <= 200),
    vessel_type  TEXT        NULL CHECK (vessel_type IS NULL OR length(vessel_type) BETWEEN 1 AND 80),
    imo          INTEGER     NULL CHECK (imo IS NULL OR imo > 0),
    mmsi         TEXT        NULL CHECK (mmsi IS NULL OR mmsi ~ '^[0-9]{9}$'),
    inserted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT sanctioned_vessels_key UNIQUE (list_source, available_at, ent_num),
    CONSTRAINT sanctioned_vessels_has_id CHECK (imo IS NOT NULL OR mmsi IS NOT NULL),
    CONSTRAINT sanctioned_vessels_published_first CHECK (available_at <= retrieved_at)
);

CREATE FUNCTION tanker_tables_guard() RETURNS trigger AS $$
BEGIN
    -- IF anidados: PL/pgSQL no corta el AND, y `sanctioned_vessels` no tiene computed_at.
    IF TG_OP = 'DELETE' AND TG_TABLE_NAME = 'tanker_estimates'
       AND current_setting('cfds.tanker_retention', true) = 'on' THEN
        IF OLD.computed_at < now() - interval '1 day' THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% es de solo agregar: solo la retención borra filas viejas', TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER tanker_estimates_no_update_or_delete
    BEFORE UPDATE OR DELETE ON tanker_estimates
    FOR EACH ROW EXECUTE FUNCTION tanker_tables_guard();
CREATE TRIGGER sanctioned_vessels_no_update_or_delete
    BEFORE UPDATE OR DELETE ON sanctioned_vessels
    FOR EACH ROW EXECUTE FUNCTION tanker_tables_guard();
