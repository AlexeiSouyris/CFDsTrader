#!/bin/sh
# Instalación de un comando de la terminal en modo producción (#878, ADR 0019 fase 1).
#
#   sh infra/scripts/install.sh                 # todo, con el arranque automático
#   sh infra/scripts/install.sh --no-autostart  # solo compila; se arranca a mano (abajo)
#
# 1. Revisa las herramientas (cargo, node/npm, docker) y que exista el .env (no lo muestra).
# 2. Levanta PostgreSQL y Redis con Docker (infra/docker-compose.yml).
# 3. Compila la UI (`npm ci` + `npm run build` → ui/dist) y el gateway en release.
# 4. Instala el arranque con CFDS_UI_MODE=prod: el gateway sirve la UI en la dirección de
#    config/gateway.toml (sin Vite). macOS: launchd (install_autostart.sh). Linux: un servicio de
#    usuario de systemd.
#
# Correrlo de nuevo actualiza todo (por ejemplo, después de un `git pull`). El modo dev sigue
# igual: `sh infra/scripts/ui_liquidez.sh` (Vite) o `sh infra/scripts/install_autostart.sh`.
# A mano, sin arranque automático: `CFDS_UI_MODE=prod sh infra/scripts/ui_liquidez.sh`.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
AUTOSTART=1
case "${1:-}" in
  "") ;;
  --no-autostart) AUTOSTART=0 ;;
  *) echo "uso: sh infra/scripts/install.sh [--no-autostart]" >&2; exit 2 ;;
esac

OS=$(uname -s)
case "$OS" in
  Darwin | Linux) ;;
  *) echo "❌ sistema no soportado: $OS (macOS o Linux; Windows más adelante)" >&2; exit 2 ;;
esac

missing=""
for tool in cargo node npm docker curl; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
  echo "❌ faltan:$missing (ver docs/guides/puesta-en-marcha-local.md §1)" >&2
  exit 2
fi
if [ ! -f "$ROOT/.env" ]; then
  echo "❌ falta $ROOT/.env: cp .env.example .env y completarlo a mano (guía §3)" >&2
  exit 2
fi

echo "▶ PostgreSQL y Redis (Docker)…"
if ! docker compose -f "$ROOT/infra/docker-compose.yml" --env-file "$ROOT/.env" up -d --wait; then
  echo "❌ Docker no levantó la base (¿Docker Desktop abierto?)" >&2
  exit 1
fi

echo "▶ compilando la UI…"
cd "$ROOT/ui"
if [ ! -f node_modules/.package-lock.json ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
  npm ci
fi
npm run build
test -f "$ROOT/ui/dist/index.html"

echo "▶ compilando el gateway (release)…"
(cd "$ROOT/engine" && cargo build --release --quiet -p cfds-gateway)

if [ "$AUTOSTART" = 0 ]; then
  echo "✅ listo. Para arrancar: CFDS_UI_MODE=prod sh infra/scripts/ui_liquidez.sh"
  exit 0
fi

if [ "$OS" = Darwin ]; then
  CFDS_UI_MODE=prod sh "$ROOT/infra/scripts/install_autostart.sh"
else
  # Linux: servicio de usuario de systemd (sin el link de Tailscale: usar `tailscale serve`).
  UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
  mkdir -p "$UNIT_DIR" "$ROOT/logs"
  P="$(dirname "$(command -v node)"):$(dirname "$(command -v cargo)"):/usr/local/bin:/usr/bin:/bin"
  sed -e "s#@ROOT@#$ROOT#g" -e "s#@PATH@#$P#g" \
    "$ROOT/infra/systemd/cfdstrader-terminal.service" > "$UNIT_DIR/cfdstrader-terminal.service"
  systemctl --user daemon-reload
  systemctl --user enable --now cfdstrader-terminal.service
  systemctl --user restart cfdstrader-terminal.service
  echo "✅ arranque automático instalado (systemctl --user status cfdstrader-terminal)"
fi
BIND=$(sed -n 's/^bind *= *"\(.*\)"/\1/p' "$ROOT/config/gateway.toml")
echo "✅ terminal en http://$BIND (puede tardar unos segundos en arrancar)"
