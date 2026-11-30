-- Notas del Diario (#923, herramienta tool.journal_notes de la lección 3.4).
-- Contrato: contracts/journal_note.v1. Las escribe el gateway con POST /api/v1/journal/notes, en su
-- propia transacción de escritura, con el token anti-CSRF; las lee GET /api/v1/journal/notes.
--
-- Solo agregar, como el resto del diario: una nota guardada no se edita ni se borra (trigger). El
-- id lo elige la UI (UUID): volver a mandar la misma nota no la duplica.

CREATE TABLE journal_notes (
    id             TEXT PRIMARY KEY
        CHECK (id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
    followed_plan  TEXT NOT NULL CHECK (followed_plan IN ('yes', 'partly', 'no')),
    what_happened  TEXT NOT NULL
        CHECK (char_length(what_happened) BETWEEN 1 AND 1000 AND what_happened = btrim(what_happened)),
    what_to_change TEXT NOT NULL
        CHECK (char_length(what_to_change) <= 1000 AND what_to_change = btrim(what_to_change)),
    written_at     TIMESTAMPTZ NOT NULL
);

CREATE INDEX journal_notes_written_at ON journal_notes (written_at DESC, id DESC);

CREATE FUNCTION journal_notes_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'journal_notes es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journal_notes_no_update_or_delete
    BEFORE UPDATE OR DELETE ON journal_notes
    FOR EACH ROW EXECUTE FUNCTION journal_notes_append_only();
