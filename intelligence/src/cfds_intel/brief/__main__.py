"""Brief diario (#1122). Lo corre cron después de las 06:00 UTC:

    DATABASE_URL=... uv run python -m cfds_intel.brief [--guardar] [--forzar] [--sin-modelo]

- Antes de `[brief] not_before_utc` no hace nada (cron lo llama en horario local de Madrid).
- Con `--guardar`, si ya hay brief del día no hace nada (salvo `--forzar`, que agrega otra
  versión). Sin `--guardar`, imprime el documento y no escribe.
- `--sin-modelo`: solo la plantilla (sin Ollama).
- `--ahora 2026-12-01T06:00:00Z`: arma (sin guardar) el brief como se habría armado a esa hora,
  para revisar el texto. No se combina con `--guardar`.
"""

import argparse
import json
import os
import sys
from datetime import UTC, datetime
from pathlib import Path

import psycopg

from cfds_intel.brief import store
from cfds_intel.brief.facts import gather, load_brief_config
from cfds_intel.brief.generate import compose
from cfds_intel.llm.config import DEFAULT_PATH, load
from cfds_intel.llm.ollama import Ollama


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="python -m cfds_intel.brief")
    p.add_argument("--guardar", action="store_true")
    p.add_argument("--forzar", action="store_true")
    p.add_argument("--sin-modelo", action="store_true")
    p.add_argument("--ahora", type=datetime.fromisoformat)
    args = p.parse_args(argv)
    if args.ahora is not None and (args.guardar or args.ahora.tzinfo is None):
        p.error("--ahora va con zona horaria y sin --guardar")
    llm = load()
    cfg = load_brief_config(llm.raw, Path(DEFAULT_PATH).parent / "chokepoints.toml")
    now = datetime.now(UTC) if args.ahora is None else args.ahora.astimezone(UTC)
    if now.time() < cfg.not_before:
        print(f"{now:%H:%M} UTC: antes de {cfg.not_before:%H:%M} UTC, nada que hacer")
        return 0
    day = now.date()
    with psycopg.connect(os.environ["DATABASE_URL"]) as conn:
        if args.guardar and not args.forzar and store.exists(conn, day):
            print(f"brief del {day} ya guardado")
            return 0
        facts = gather(conn, now, cfg)
        conn.rollback()
        client = None if args.sin_modelo else Ollama(llm)
        doc = compose(day, now, facts, llm, cfg, client)
        if args.guardar:
            store.insert(conn, doc)
            conn.commit()
            print(
                f"brief del {day} guardado: {doc['generator']}, {len(facts)} hechos, "
                f"{doc['attempts']} intentos, {len(doc['rejected'])} rechazados"
            )
        else:
            json.dump(doc, sys.stdout, ensure_ascii=False, indent=2)
            print()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
