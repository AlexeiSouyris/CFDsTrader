#!/bin/sh
# Instala el arranque automático de la Mac mini (#863):
# - Docker Desktop como ítem de inicio de sesión.
# - LaunchAgents com.cfdstrader.terminal (gateway + UI) y com.cfdstrader.tailnet (link de Tailscale).
# Correrlo de nuevo los reinstala. Para sacarlos: infra/scripts/install_autostart.sh --remove
#
# Modo (#878): sin variable, `dev` (Vite en 5173, como siempre). Con CFDS_UI_MODE=prod (lo usa
# install.sh), la terminal corre el gateway en release sirviendo ui/dist, y el link de Tailscale
# reenvía al gateway ([server] bind de config/gateway.toml) en vez de a Vite. El puerto de la
# tailnet sigue siendo 5173 en los dos modos.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
MODE=${CFDS_UI_MODE:-dev}
case "$MODE" in
  dev) TAILNET_TARGET="localhost:5173" ;;
  prod) TAILNET_TARGET=$(sed -n 's/^bind *= *"\(.*\)"/\1/p' "$ROOT/config/gateway.toml") ;;
  *) echo "❌ CFDS_UI_MODE tiene que ser dev o prod (no $MODE)" >&2; exit 2 ;;
esac
AGENTS="$HOME/Library/LaunchAgents"
UID_=$(id -u)

for job in terminal tailnet; do
  launchctl bootout "gui/$UID_/com.cfdstrader.$job" 2>/dev/null || true
  rm -f "$AGENTS/com.cfdstrader.$job.plist"
done
if [ "${1:-}" = "--remove" ]; then
  echo "✅ arranque automático sacado (Docker sigue como ítem de inicio)"
  exit 0
fi

# PATH con cargo, node/npx (nvm) y Homebrew tal como están en esta sesión.
NODE_DIR=$(dirname "$(command -v node)")
CARGO_DIR=$(dirname "$(command -v cargo)")
P="$NODE_DIR:$CARGO_DIR:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"

mkdir -p "$AGENTS" "$ROOT/logs"
for job in terminal tailnet; do
  sed -e "s#@ROOT@#$ROOT#g" -e "s#@PATH@#$P#g" \
    -e "s#@UI_MODE@#$MODE#g" -e "s#@TAILNET_TARGET@#$TAILNET_TARGET#g" \
    "$ROOT/infra/launchd/com.cfdstrader.$job.plist" > "$AGENTS/com.cfdstrader.$job.plist"
  plutil -lint "$AGENTS/com.cfdstrader.$job.plist" >/dev/null
  launchctl bootstrap "gui/$UID_" "$AGENTS/com.cfdstrader.$job.plist"
done

osascript -e 'tell application "System Events" to if not (exists login item "Docker") then make login item at end with properties {path:"/Applications/Docker.app", hidden:true}' >/dev/null
echo "✅ arranque automático instalado, modo $MODE (logs en logs/autostart_*.log)"
