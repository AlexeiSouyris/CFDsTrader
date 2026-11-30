#!/bin/sh
# Servicio de AISStream (ADR 0022 fase 2, #1016): lo corre launchd (com.cfdstrader.ais), que lo
# vuelve a levantar si muere. Toma AISSTREAM_API_KEY y DATABASE_URL del .env (nunca se imprimen).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT/intelligence"
set -a
. ../.env
set +a
exec uv run python -m cfds_intel.chokepoints ais --serve
