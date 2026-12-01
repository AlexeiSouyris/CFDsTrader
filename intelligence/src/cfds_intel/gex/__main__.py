"""Foto diaria de GEX del SPX (ADR 0026 aprobado, opción B: archivo guardado por el dueño, #1085).

```text
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gex snapshot
CFDS_DATA_MACHINE=1 DATABASE_URL=... uv run python -m cfds_intel.gex snapshot --file cadena.json
uv run python -m cfds_intel.gex inventory --file cadena.json
```
- `snapshot` en modo archivo (`[source] mode = "file"`, el aprobado): toma el `*.json` más nuevo
  de `inbox_dir` (o el de `--file`), calcula el GEX y la base y guarda cadena y foto juntas.
  Nunca pide nada a Cboe. Apto para cron o launchd: sin archivo nuevo, no hace nada y sale con 0.
  - §5b: la foto vale desde `retrieved_at` = la más tardía entre la hora del archivo (mtime) y la
    de la ingesta. El spot es el cierre de contado anterior a la hora del archivo.
  - Un archivo guardado después de `[schedule] latest_local` (Nueva York, día hábil) o hace más de
    `max_file_age_minutes` se rechaza (pasa a `rejected_dir`). Guardado, pasa a `done_dir`.
  - Con `[source.fields]` vacío imprime el inventario de campos (claves y tipos, sin valores), deja
    el archivo donde está y sale con 0: ver docs/guides/gex-archivo-cboe.md.
- `snapshot` en modo `fetch` (NO aprobado: 403 de Cloudflare): un pedido a las horas de
  `[schedule] times_utc`; después de `latest_local` se niega.
- `inventory --file`: solo imprime el inventario de campos. No guarda nada ni necesita base.
- **Apagado** con `[source] enabled = false`: no pide nada, no lee archivos y sale con 0.

Solo guarda en la máquina de datos (`CFDS_DATA_MACHINE=1`). Si algo falla, no guarda y sale con 1.
"""

import os
import shutil
import sys
from collections.abc import Callable, Mapping
from datetime import UTC, datetime, timedelta
from pathlib import Path

import psycopg

from cfds_intel.gex.basis import compute_basis, spot_at
from cfds_intel.gex.chain import fetch_chain, field_inventory, parse_chain
from cfds_intel.gex.config import GexConfig, GexError, ScheduleConfig, SourceConfig, load_config
from cfds_intel.gex.levels import compute
from cfds_intel.gex.store import candle_close, insert_snapshot, snapshot_doc

ROOT = Path(__file__).resolve().parents[4]
CONFIG = ROOT / "config" / "gex.toml"
USAGE = "uso: python -m cfds_intel.gex snapshot [--file RUTA] | inventory --file RUTA"
OFF = "gex: apagado ([source] enabled = false): no se pide nada"

Connect = Callable[[], psycopg.Connection]


def due(now: datetime, sch: ScheduleConfig) -> bool:
    """¿`now` cae dentro de la ventana de alguna hora de `times_utc`?"""
    for t in sch.times_utc:
        start = datetime.combine(now.astimezone(UTC).date(), t, UTC)
        if start <= now < start + timedelta(minutes=sch.window_minutes):
            return True
    return False


def too_late(now: datetime, sch: ScheduleConfig) -> bool:
    local = now.astimezone(sch.timezone)
    return local.weekday() < 5 and local.time() > sch.latest_local


def run(
    cfg: GexConfig,
    text: str,
    conn: psycopg.Connection,
    now: datetime,
    captured: datetime | None = None,
) -> str:
    """`captured`: hora de los datos (la del archivo); `now`: desde cuándo valen (§5b)."""
    captured = captured or now
    retrieved_at = max(captured, now)
    chain = parse_chain(text, cfg.source.fields)
    at = spot_at(captured, cfg.basis, cfg.schedule)
    result = compute(chain, captured, cfg)
    bases = []
    for t in cfg.basis.targets:
        b = compute_basis(t.label, chain.spot, candle_close(conn, t, at, cfg.basis.max_lag_minutes))
        if b is not None:
            bases.append(b)
    doc = snapshot_doc(cfg, retrieved_at, at, result, bases)
    n = insert_snapshot(conn, cfg, retrieved_at, chain, doc)
    return (
        f"gex: {n} contratos guardados, {result.contracts_used} usados; régimen {result.regime}, "
        f"zero-gamma {result.zero_gamma}, call wall {result.call_wall}, "
        f"put wall {result.put_wall}; "
        f"base: {', '.join(f'{b.target} {b.basis}' for b in bases) or 'sin vela propia'}"
    )


def newest_json(inbox: Path) -> Path | None:
    """El `*.json` más nuevo de la bandeja (por mtime), o `None`."""
    if not inbox.is_dir():
        return None
    files = [p for p in inbox.glob("*.json") if p.is_file()]
    return max(files, key=lambda p: p.stat().st_mtime) if files else None


def mtime(path: Path) -> datetime:
    return datetime.fromtimestamp(path.stat().st_mtime, UTC)


def _move(path: Path, folder: Path) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    dest = folder / path.name
    if dest.exists():
        dest = folder / f"{path.stem}-{int(path.stat().st_mtime)}{path.suffix}"
    return Path(shutil.move(str(path), dest))


def _outside_repo(src: SourceConfig) -> None:
    for d in (src.inbox_dir, src.done_dir, src.rejected_dir):
        if d.resolve().is_relative_to(ROOT):
            raise GexError(f"{d} está dentro del repo: los datos de Cboe no se guardan en git")


def from_file(cfg: GexConfig, path: Path, connect: Connect, now: datetime, *, inbox: bool) -> int:
    """Modo archivo. `inbox`: el archivo vino de la bandeja, así que se mueve al terminar."""
    src = cfg.source
    if src.fields.missing():
        print(
            f"gex: [source.fields] vacío: inventario de {path.name} (claves y tipos, sin valores)"
        )
        for line in field_inventory(path.read_text()):
            print(f"  {line}")
        print("gex: llenar [source.fields] con estas rutas (docs/guides/gex-archivo-cboe.md)")
        return 0
    captured = mtime(path)
    why = None
    if too_late(captured, cfg.schedule):
        why = "se guardó después de [schedule] latest_local: el spot no sería el cierre anterior"
    elif now - captured > timedelta(minutes=src.max_file_age_minutes):
        why = f"tiene más de {src.max_file_age_minutes} minutos: no es la foto de hoy"
    elif captured - now > timedelta(minutes=5):
        why = "tiene hora del futuro"
    if why:
        print(f"gex: {path.name} {why}", file=sys.stderr)
        if inbox:
            _move(path, src.rejected_dir)
        return 1
    try:
        text = path.read_text()
        with connect() as conn:
            print(run(cfg, text, conn, now, captured))
    except (GexError, psycopg.Error):
        if inbox:
            _move(path, src.rejected_dir)
        raise
    if inbox:
        _move(path, src.done_dir)
    return 0


def _connect() -> psycopg.Connection:
    return psycopg.connect(os.environ["DATABASE_URL"])


def main(
    args: list[str],
    env: Mapping[str, str],
    connect: Connect = _connect,
    now: datetime | None = None,
    fetch: Callable[[GexConfig], str] = lambda c: fetch_chain(c.source),
    config_text: str | None = None,
) -> int:
    file: Path | None = None
    cmd = args[:1]
    if cmd == ["inventory"]:
        if len(args) != 3 or args[1] != "--file":
            print(USAGE, file=sys.stderr)
            return 2
        try:
            for line in field_inventory(Path(args[2]).read_text()):
                print(line)
        except (GexError, OSError) as e:
            print(f"gex: {e}", file=sys.stderr)
            return 1
        return 0
    if cmd != ["snapshot"] or len(args) not in (1, 3) or (len(args) == 3 and args[1] != "--file"):
        print(USAGE, file=sys.stderr)
        return 2
    if len(args) == 3:
        file = Path(args[2])
    if env.get("CFDS_DATA_MACHINE") != "1":
        print("⚠️  gex: solo guarda en la máquina de datos (CFDS_DATA_MACHINE=1)", file=sys.stderr)
        return 2
    now = now or datetime.now(UTC)
    try:
        cfg = load_config(config_text if config_text is not None else CONFIG.read_text())
        if not cfg.source.enabled:
            print(OFF)
            return 0
        if cfg.source.mode == "file":
            _outside_repo(cfg.source)
            if file is not None:
                return from_file(cfg, file, connect, now, inbox=False)
            path = newest_json(cfg.source.inbox_dir)
            if path is None:
                print(f"gex: no hay *.json en {cfg.source.inbox_dir}")
                return 0
            return from_file(cfg, path, connect, now, inbox=True)
        if too_late(now, cfg.schedule):
            print("gex: ya pasó [schedule] latest_local: el spot no sería el cierre anterior")
            return 0
        if file is None and not due(now, cfg.schedule):
            print("gex: no es hora ([schedule] times_utc)")
            return 0
        text = file.read_text() if file is not None else fetch(cfg)
        with connect() as conn:
            print(run(cfg, text, conn, now))
    except (GexError, OSError, psycopg.Error) as e:
        print(f"gex: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], os.environ))
