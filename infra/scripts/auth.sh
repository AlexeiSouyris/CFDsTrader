#!/bin/sh
# Alta y reseteo de la cuenta del dueño (#960, ADR 0014 §1). SOLO en el Mac mini.
#
#   sh infra/scripts/auth.sh enroll   # imprime un código de alta de un solo uso
#   sh infra/scripts/auth.sh reset    # borra contraseña, TOTP y códigos, cierra las sesiones
#                                     # e imprime un código de alta nuevo (pide escribir RESET)
#
# - Carga el .env de la carpeta del repo (DATABASE_URL) sin mostrarlo.
# - Aplica las migraciones pendientes (la 0060 crea las tablas del ingreso).
# - Corre auth_enroll o auth_reset (crate cfds-auth). Guía: docs/guides/login-2fa.md.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
case "${1:-}" in
  enroll) BIN=auth_enroll ;;
  reset) BIN=auth_reset ;;
  *) echo "uso: sh infra/scripts/auth.sh enroll|reset" >&2; exit 2 ;;
esac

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

cd "$ROOT/engine"
cargo run -q -p cfds-storage --example migrate
cargo run -q -p cfds-auth --bin "$BIN"
