#!/bin/sh
# Instala el servicio de AISStream (ADR 0022 fase 2, #1016) como LaunchAgent com.cfdstrader.ais:
# arranca al iniciar sesión y launchd lo vuelve a levantar si muere (el proceso además se reconecta
# solo ante cortes). Log en logs/ais.log. Correrlo de nuevo lo reinstala.
# Para sacarlo: infra/scripts/install_ais_service.sh --remove
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
AGENTS="$HOME/Library/LaunchAgents"
UID_=$(id -u)
PLIST="$AGENTS/com.cfdstrader.ais.plist"

launchctl bootout "gui/$UID_/com.cfdstrader.ais" 2>/dev/null || true
rm -f "$PLIST"
if [ "${1:-}" = "--remove" ]; then
  echo "✅ servicio de AISStream sacado"
  exit 0
fi

UV_DIR=$(dirname "$(command -v uv)")
P="$UV_DIR:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
mkdir -p "$AGENTS" "$ROOT/logs"
sed -e "s#@ROOT@#$ROOT#g" -e "s#@PATH@#$P#g" "$ROOT/infra/launchd/com.cfdstrader.ais.plist" > "$PLIST"
plutil -lint "$PLIST" >/dev/null
launchctl bootstrap "gui/$UID_" "$PLIST"
echo "✅ servicio de AISStream instalado (log en logs/ais.log)"
