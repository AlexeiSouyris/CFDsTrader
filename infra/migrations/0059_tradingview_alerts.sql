-- Alertas de TradingView recibidas por el webhook del gateway (#944). Contrato:
-- contracts/tradingview_alert.v1. Las escribe solo el gateway (POST /api/v1/tradingview/webhook,
-- autenticado con un secreto compartido), en su propia transacción de escritura.
-- (0058 es de journal_notes, #923.)
--
-- SOLO INFORMATIVAS: nada del motor las lee para decidir. El runner, el broker simulado y el
-- riesgo no tocan esta tabla; solo la muestran la Terminal y el Diario.
--
-- SOLO AGREGAR: el trigger no deja modificar ni borrar nunca.

CREATE TABLE tradingview_alerts (
    seq         BIGSERIAL   PRIMARY KEY,
    -- Cuándo la recibió el gateway (UTC).
    received_at TIMESTAMPTZ NOT NULL,
    -- {{ticker}}, {{exchange}} e {{interval}} de TradingView, tal como llegaron.
    ticker      TEXT        CHECK (ticker IS NULL OR ticker ~ '^[A-Za-z0-9._:!/-]{1,64}$'),
    exchange    TEXT        CHECK (exchange IS NULL OR exchange ~ '^[A-Za-z0-9._-]{1,32}$'),
    interval    TEXT        CHECK (interval IS NULL OR interval ~ '^[A-Za-z0-9]{1,8}$'),
    -- Un precio que manda TradingView ({{close}}): solo se muestra, nunca entra a un cálculo.
    price       NUMERIC,
    -- La hora que manda TradingView ({{timenow}}), si la manda.
    alert_time  TIMESTAMPTZ,
    message     TEXT        NOT NULL CHECK (length(message) BETWEEN 1 AND 1000),
    inserted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Las últimas primero; a igual hora, el orden en que se guardaron.
CREATE INDEX tradingview_alerts_latest_idx ON tradingview_alerts (received_at DESC, seq DESC);

CREATE FUNCTION tradingview_alerts_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'tradingview_alerts es de solo agregar: no se modifica ni se borra';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER tradingview_alerts_no_update_or_delete
    BEFORE UPDATE OR DELETE ON tradingview_alerts
    FOR EACH ROW EXECUTE FUNCTION tradingview_alerts_append_only();
