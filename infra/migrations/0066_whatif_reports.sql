-- ¿Y si…? (#1041): episodios históricos de cada shock de config/whatif.toml y reacciones de los
-- objetivos. El documento entero es contracts/whatif_report.v1. Lo calcula y lo escribe Python
-- (`python -m cfds_intel.analogs.whatif --guardar`); lo leen el gateway y la UI. Solo datos anteriores al
-- fuera de muestra. Distribución de episodios pasados, no un pronóstico.
-- Tabla de SOLO AGREGAR: un informe guardado no cambia. Si se recalcula igual, no se repite.

CREATE TABLE whatif_reports (
    id             BIGINT      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    config_version INTEGER     NOT NULL CHECK (config_version >= 1),
    computed_at    TIMESTAMPTZ NOT NULL,
    document       JSONB       NOT NULL,
    inserted_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT whatif_reports_same_version CHECK (
        (document ->> 'config_version')::integer = config_version
    )
);

CREATE FUNCTION whatif_reports_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'whatif_reports es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER whatif_reports_no_update_or_delete
    BEFORE UPDATE OR DELETE ON whatif_reports
    FOR EACH ROW EXECUTE FUNCTION whatif_reports_append_only();
