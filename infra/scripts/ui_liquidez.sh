#!/bin/sh
# Levanta la vista de liquidez en vivo (#231): el gateway del motor (solo lectura) y la UI.
#
#   infra/scripts/ui_liquidez.sh
#
# - Carga el .env de la carpeta del repo (DATABASE_URL) sin mostrarlo.
# - Compila y arranca `cfds-gateway` en la dirección de config/gateway.toml. La sesión de
#   PostgreSQL es de solo lectura: el gateway no puede escribir nada.
# - Arranca `npm run dev` de la UI, que manda /api al gateway, y abre el navegador directo en
#   #liquidez (sin la pantalla de ingreso de la maqueta).
# - Ctrl+C corta los dos.
#
# Modo producción (#878, ADR 0019 fase 1): `CFDS_UI_MODE=prod sh infra/scripts/ui_liquidez.sh`.
# Sin Vite: compila el gateway en release y el gateway mismo sirve ui/dist (si falta, la compila)
# en la dirección de config/gateway.toml, con el token anti-CSRF puesto del lado del servidor.
# Sin la variable (o con CFDS_UI_MODE=dev), todo sigue como antes.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MODE=${CFDS_UI_MODE:-dev}
case "$MODE" in
  dev | prod) ;;
  *) echo "❌ CFDS_UI_MODE tiene que ser dev o prod (no $MODE)" >&2; exit 2 ;;
esac
# El directorio de compilación compartido, si está definido (CARGO_TARGET_DIR).
TARGET=${CARGO_TARGET_DIR:-$ROOT/engine/target}

if [ ! -f "$ROOT/.env" ]; then
  echo "❌ falta $ROOT/.env (copiar .env.example y completar DATABASE_URL)" >&2
  exit 2
fi
set -a
. "$ROOT/.env"
set +a
if [ -z "${DATABASE_URL:-}" ]; then
  echo "❌ el .env no define DATABASE_URL" >&2
  exit 2
fi

BIND=$(sed -n 's/^bind *= *"\(.*\)"/\1/p' "$ROOT/config/gateway.toml")

# Instala si falta node_modules o si package-lock.json cambió desde la última instalación (#613).
ui_deps() {
  if [ ! -f node_modules/.package-lock.json ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
    npm ci
  fi
}

if [ "$MODE" = prod ]; then
  # El gateway lee ui/dist al arrancar: la UI tiene que estar compilada antes. Se recompila si
  # falta o si quedó vieja (algún fuente más nuevo que dist/index.html, por ejemplo tras un
  # `git pull`, #949).
  DIST="$ROOT/ui/dist/index.html"
  if [ ! -f "$DIST" ] || [ -n "$(find "$ROOT/ui/src" "$ROOT/ui/public" "$ROOT/ui/index.html" \
    "$ROOT/ui/package-lock.json" "$ROOT/ui/vite.config.ts" -newer "$DIST" -print -quit 2>/dev/null)" ]; then
    echo "▶ compilando la UI…"
    (cd "$ROOT/ui" && ui_deps && npm run build)
  fi
  echo "▶ compilando el gateway (release)…"
  (cd "$ROOT/engine" && cargo build --release --quiet -p cfds-gateway)
  GATEWAY_BIN="$TARGET/release/cfds-gateway"
else
  echo "▶ compilando el gateway…"
  (cd "$ROOT/engine" && cargo build --quiet -p cfds-gateway)
  GATEWAY_BIN="$TARGET/debug/cfds-gateway"
fi

"$GATEWAY_BIN" &
GATEWAY_PID=$!
trap 'kill "$GATEWAY_PID" 2>/dev/null || true' EXIT INT TERM

# Espera a que el gateway conteste (hasta 30 s). /api/v1/health no pide sesión (#960).
i=0
until curl -fsS "http://$BIND/api/v1/health" >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -ge 30 ] || ! kill -0 "$GATEWAY_PID" 2>/dev/null; then
    echo "❌ el gateway no arrancó (¿PostgreSQL está levantado?)" >&2
    exit 1
  fi
  sleep 1
done
echo "✅ gateway en http://$BIND (solo lectura)"

if [ "$MODE" = prod ]; then
  echo "✅ terminal en http://$BIND (UI servida por el gateway)"
  if [ -z "${CFDS_NO_OPEN:-}" ] && command -v open >/dev/null 2>&1; then
    open "http://$BIND/#liquidez"
  fi
  # El gateway queda en primer plano: si se cae, este script termina (y launchd lo relanza).
  wait "$GATEWAY_PID"
  exit $?
fi

cd "$ROOT/ui"
ui_deps
# CFDS_NO_OPEN=1 (arranque automático, #863): no abre el navegador.
if [ -n "${CFDS_NO_OPEN:-}" ]; then
  VITE_SKIP_SIGNIN=1 exec npx vite
fi
VITE_SKIP_SIGNIN=1 npx vite --open '/#liquidez'
