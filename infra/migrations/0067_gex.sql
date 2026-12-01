-- Exposición gamma (GEX) del SPX desde la cadena de opciones diferida de Cboe (ADR 0026, #1085).
-- Columnas = contratos `option_chain_quote.v1` y `gex_snapshot.v1`. Las escribe Python
-- (`cfds_intel.gex snapshot`, apagado por config hasta aprobar el ADR); el gateway solo lee.
-- Los niveles valen solo desde `retrieved_at` (§5b). Solo agregar: nada se cambia ni se borra.

CREATE TABLE option_chain_quotes (
    source        TEXT        NOT NULL CHECK (source ~ '^[a-z][a-z0-9_]{0,31}$'),
    underlying    TEXT        NOT NULL CHECK (underlying ~ '^[A-Z0-9]{1,10}$'),
    retrieved_at  TIMESTAMPTZ NOT NULL,
    spot          NUMERIC     NOT NULL CHECK (spot > 0),
    symbol        TEXT        NOT NULL CHECK (symbol ~ '^[A-Z]{1,6}[0-9]{6}[CP][0-9]{8}$'),
    root          TEXT        NOT NULL CHECK (root ~ '^[A-Z]{1,6}$'),
    expiry        DATE        NOT NULL,
    option_type   TEXT        NOT NULL CHECK (option_type IN ('C', 'P')),
    strike        NUMERIC     NOT NULL CHECK (strike > 0),
    open_interest NUMERIC     NOT NULL CHECK (open_interest >= 0),
    iv            NUMERIC     NULL CHECK (iv IS NULL OR iv > 0),
    gamma         NUMERIC     NULL CHECK (gamma IS NULL OR gamma >= 0),
    inserted_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT option_chain_quotes_key UNIQUE (source, underlying, retrieved_at, symbol)
);

CREATE TABLE gex_snapshots (
    source         TEXT        NOT NULL CHECK (source ~ '^[a-z][a-z0-9_]{0,31}$'),
    underlying     TEXT        NOT NULL CHECK (underlying ~ '^[A-Z0-9]{1,10}$'),
    retrieved_at   TIMESTAMPTZ NOT NULL,
    spot           NUMERIC     NOT NULL CHECK (spot > 0),
    spot_at        TIMESTAMPTZ NOT NULL,
    contracts_used INTEGER     NOT NULL CHECK (contracts_used >= 0),
    gamma_source   TEXT        NOT NULL CHECK (gamma_source IN ('source', 'black_scholes', 'mixed')),
    total_gex      NUMERIC     NOT NULL,
    regime         TEXT        NOT NULL CHECK (regime IN ('positive', 'negative', 'neutral')),
    zero_gamma     NUMERIC     NULL CHECK (zero_gamma IS NULL OR zero_gamma > 0),
    call_wall      NUMERIC     NULL CHECK (call_wall IS NULL OR call_wall > 0),
    put_wall       NUMERIC     NULL CHECK (put_wall IS NULL OR put_wall > 0),
    -- [{strike, call_gex, put_gex, net_gex}] y [strike], decimales en texto (gex_snapshot.v1).
    strikes        JSONB       NOT NULL CHECK (jsonb_typeof(strikes) = 'array'),
    top_levels     JSONB       NOT NULL CHECK (jsonb_typeof(top_levels) = 'array'),
    -- [{target, basis, close, candle_end}]: estimación, nivel propio = nivel SPX + basis.
    basis          JSONB       NOT NULL CHECK (jsonb_typeof(basis) = 'array'),
    inserted_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT gex_snapshots_key UNIQUE (source, underlying, retrieved_at),
    CONSTRAINT gex_snapshots_spot_first CHECK (spot_at <= retrieved_at)
);

CREATE INDEX gex_snapshots_recent ON gex_snapshots (underlying, retrieved_at DESC);

CREATE FUNCTION gex_tables_append_only() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% es de solo agregar', TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER option_chain_quotes_append_only
    BEFORE UPDATE OR DELETE ON option_chain_quotes
    FOR EACH ROW EXECUTE FUNCTION gex_tables_append_only();
CREATE TRIGGER gex_snapshots_append_only
    BEFORE UPDATE OR DELETE ON gex_snapshots
    FOR EACH ROW EXECUTE FUNCTION gex_tables_append_only();
