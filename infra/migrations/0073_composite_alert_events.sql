-- Avisos de las alertas compuestas (#1121, contrato `composite_alert_event.v1`). Los escribe el
-- gateway cuando una regla de config/composite_alerts.toml se cumple (un aviso por regla como
-- mucho cada `cooldown_hours`). SOLO AVISOS: nada del broker, el runner ni el riesgo lee esta
-- tabla (test `composite_alerts_never_reach_orders`). Solo agregar.
CREATE TABLE composite_alert_events (
    seq         BIGSERIAL   PRIMARY KEY,
    rule_id     TEXT        NOT NULL CHECK (rule_id ~ '^[a-z0-9_]{1,64}$'),
    rule_name   TEXT        NOT NULL CHECK (length(rule_name) BETWEEN 1 AND 200),
    fired_at    TIMESTAMPTZ NOT NULL,
    -- Cada condición con su texto, el valor observado y si se cumplía (para el Diario).
    conditions  JSONB       NOT NULL CHECK (jsonb_typeof(conditions) = 'array'),
    inserted_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT composite_alert_events_key UNIQUE (rule_id, fired_at)
);

CREATE INDEX composite_alert_events_recent ON composite_alert_events (fired_at DESC);

CREATE FUNCTION composite_alert_events_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'composite_alert_events es de solo agregar';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER composite_alert_events_no_update_or_delete
    BEFORE UPDATE OR DELETE ON composite_alert_events
    FOR EACH ROW EXECUTE FUNCTION composite_alert_events_append_only();
