-- Fotos de mercados binarios de Kalshi y Polymarket desde sus APIs públicas (ADR 0028, #1129).
-- Columnas = contrato `prediction_market_quote.v1`. Las escribe Python
-- (`cfds_intel.prediction_markets`); el gateway solo lee y calcula la probabilidad implícita.
--
-- Solo agregar: cada corrida es una foto nueva con su retrieved_at (hora de nuestra lectura, §5b).
-- Lo único que borra es la retención de `[common] retention_days`, con la llave
-- `SET LOCAL cfds.pm_retention = 'on'` y solo filas de más de 30 días.
CREATE TABLE prediction_market_quotes (
    venue             TEXT          NOT NULL CHECK (venue IN ('kalshi', 'polymarket')),
    market_id         TEXT          NOT NULL CHECK (length(market_id) BETWEEN 1 AND 200),
    event_id          TEXT          NOT NULL CHECK (length(event_id) BETWEEN 1 AND 300),
    event_title       TEXT          NOT NULL CHECK (length(event_title) <= 500),
    question          TEXT          NOT NULL CHECK (length(question) BETWEEN 1 AND 1000),
    label             TEXT          NULL CHECK (label IS NULL OR length(label) <= 300),
    tag               TEXT          NOT NULL CHECK (tag ~ '^[A-Za-z0-9_-]{1,60}$'),
    strike_type       TEXT          NULL CHECK (strike_type IS NULL OR length(strike_type) <= 40),
    floor_strike      NUMERIC       NULL,
    cap_strike        NUMERIC       NULL,
    close_time        TIMESTAMPTZ   NULL,
    yes_bid           NUMERIC(7, 6) NULL CHECK (yes_bid BETWEEN 0 AND 1),
    yes_ask           NUMERIC(7, 6) NULL CHECK (yes_ask BETWEEN 0 AND 1),
    last_price        NUMERIC(7, 6) NULL CHECK (last_price BETWEEN 0 AND 1),
    volume            NUMERIC       NULL CHECK (volume >= 0),
    open_interest     NUMERIC       NULL CHECK (open_interest >= 0),
    source_updated_at TIMESTAMPTZ   NULL,
    retrieved_at      TIMESTAMPTZ   NOT NULL,
    inserted_at       TIMESTAMPTZ   NOT NULL DEFAULT now(),
    CONSTRAINT prediction_market_quotes_not_future
        CHECK (retrieved_at <= inserted_at + interval '5 minutes'),
    CONSTRAINT prediction_market_quotes_key UNIQUE (venue, market_id, retrieved_at)
);

CREATE INDEX prediction_market_quotes_by_tag
    ON prediction_market_quotes (venue, tag, retrieved_at DESC);

CREATE FUNCTION prediction_market_quotes_guard() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('cfds.pm_retention', true) = 'on'
       AND OLD.retrieved_at < now() - interval '30 days' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'prediction_market_quotes es de solo agregar: solo la retención borra filas viejas';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER prediction_market_quotes_no_update_or_delete
    BEFORE UPDATE OR DELETE ON prediction_market_quotes
    FOR EACH ROW EXECUTE FUNCTION prediction_market_quotes_guard();
