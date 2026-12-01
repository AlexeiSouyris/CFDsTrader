#!/bin/sh
# Instala el copiloto local (#1124) como LaunchAgent com.cfdstrader.copilot: escucha en
# 127.0.0.1 ([copilot] bind de config/llm.toml) y launchd lo vuelve a levantar si muere. No lee el
# .env. Log en logs/copilot.log. Correrlo de nuevo lo reinstala.
# Para sacarlo: infra/scripts/install_copilot_service.sh --remove
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
AGENTS="$HOME/Library/LaunchAgents"
UID_=$(id -u)
PLIST="$AGENTS/com.cfdstrader.copilot.plist"

launchctl bootout "gui/$UID_/com.cfdstrader.copilot" 2>/dev/null || true
rm -f "$PLIST"
if [ "${1:-}" = "--remove" ]; then
  echo "✅ copiloto sacado"
  exit 0
fi

UV_DIR=$(dirname "$(command -v uv)")
P="$UV_DIR:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
mkdir -p "$AGENTS" "$ROOT/logs"
sed -e "s#@ROOT@#$ROOT#g" -e "s#@PATH@#$P#g" -e "s#@UV@#$(command -v uv)#g" "$ROOT/infra/launchd/com.cfdstrader.copilot.plist" > "$PLIST"
plutil -lint "$PLIST" >/dev/null
launchctl bootstrap "gui/$UID_" "$PLIST"
echo "✅ copiloto instalado (log en logs/copilot.log)"
