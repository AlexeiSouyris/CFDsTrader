#!/bin/sh
# Pega en .env la key que copiaste al portapapeles, sin mostrarla (#1025).
#
#   1. Copiá la key (Cmd+C).
#   2. sh tools/set_key.sh NOMBRE_DE_LA_VARIABLE
#
# - Reemplaza la línea NOMBRE=... si ya existe (o una comentada "# NOMBRE="), si no la agrega.
# - Guarda una copia del .env anterior en .env.bak-<fecha> (ignorado por git).
# - Pone comillas simples si el valor tiene caracteres que rompen `. .env` (&, ?, espacios…).
# - Vacía el portapapeles al terminar. Solo muestra el largo del valor, nunca el valor.
set -eu

NAME=${1:-}
echo "$NAME" | grep -Eq '^[A-Z][A-Z0-9_]*$' || {
  echo "uso: sh tools/set_key.sh NOMBRE_EN_MAYUSCULAS" >&2
  exit 2
}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ENV="$ROOT/.env"
[ -f "$ENV" ] || touch "$ENV"

VALUE=$(pbpaste | tr -d '\r' | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')
[ -n "$VALUE" ] || { echo "❌ el portapapeles está vacío: copiá la key primero" >&2; exit 1; }
case "$VALUE" in
  *"
"*) echo "❌ el portapapeles tiene varias líneas: copiá solo la key" >&2; exit 1 ;;
  *"'"*) echo "❌ la key tiene una comilla simple: pegala a mano en .env" >&2; exit 1 ;;
esac
case "$VALUE" in
  "$NAME="*) VALUE=${VALUE#"$NAME="} ;; # copiaste la línea entera NOMBRE=valor
esac
if echo "$VALUE" | grep -Eq '^[A-Za-z0-9._:/@+=-]+$'; then
  LINE="$NAME=$VALUE"
else
  LINE="$NAME='$VALUE'"
fi

cp "$ENV" "$ENV.bak-$(date -u +%Y%m%d%H%M%S)"
TMP=$(mktemp)
grep -v -E "^#? *$NAME=" "$ENV" > "$TMP" || true
printf '%s\n' "$LINE" >> "$TMP"
cat "$TMP" > "$ENV"
rm -f "$TMP"
sh -n "$ENV" 2>/dev/null || echo "⚠️  .env no pasa sh -n: revisalo" >&2
printf '' | pbcopy
echo "✅ $NAME guardada en .env (${#VALUE} caracteres). Portapapeles vaciado."
