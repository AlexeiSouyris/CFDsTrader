-- Brief diario (#1122, épica #1031): resumen en español armado a partir de las 06:00 UTC con los
-- hechos de la base y el modelo local (Ollama). El documento entero es contracts/daily_brief.v1.
-- Lo escribe Python (`python -m cfds_intel.brief --guardar`); lo leen el gateway y la UI.
-- Tabla de SOLO AGREGAR: un brief guardado no cambia. Rehacer el de un día (`--forzar`) agrega
-- otra versión; la vigente es la de generated_at más nuevo.

CREATE TABLE daily_briefs (
    id           BIGINT      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    brief_date   DATE        NOT NULL,
    generated_at TIMESTAMPTZ NOT NULL,
    generator    TEXT        NOT NULL CHECK (generator IN ('llm', 'plantilla')),
    document     JSONB       NOT NULL,
    inserted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT daily_briefs_key UNIQUE (brief_date, generated_at),
    CONSTRAINT daily_briefs_same_day CHECK (
        (document ->> 'brief_date')::date = brief_date
        AND document ->> 'generator' = generator
        AND (generated_at AT TIME ZONE 'UTC')::date = brief_date
    )
);

CREATE INDEX daily_briefs_latest ON daily_briefs (brief_date DESC, generated_at DESC);

CREATE FUNCTION daily_briefs_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'daily_briefs es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER daily_briefs_no_update_or_delete
    BEFORE UPDATE OR DELETE ON daily_briefs
    FOR EACH ROW EXECUTE FUNCTION daily_briefs_append_only();
