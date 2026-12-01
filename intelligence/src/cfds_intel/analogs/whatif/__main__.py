"""¿Y si…? (#1041): episodios de cada shock de `config/whatif.toml` y reacciones de los objetivos,
solo con datos anteriores al fuera de muestra. Solo informativo.

```text
DATABASE_URL=... uv run python -m cfds_intel.analogs.whatif [--guardar]
```
Con `--guardar` agrega el informe (`whatif_report.v1`) a `whatif_reports` (si cambió). No usa IG.
"""

import os
import sys
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import psycopg

from cfds_intel.analogs.whatif.config import SeriesRef, load_config
from cfds_intel.analogs.whatif.data import load_obs, load_target
from cfds_intel.analogs.whatif.report import build_report
from cfds_intel.analogs.whatif.store import insert_report
from cfds_intel.models.splits import SplitError, load_split_config, plan

CONFIG = Path(__file__).resolve().parents[5] / "config"


def render(doc: dict[str, Any]) -> str:
    lines = []
    for s in doc["shocks"]:
        lines.append(f"{s['label']}: {len(s['episodes'])} episodios")
        for t in s["targets"]:
            cells = []
            for h in t["horizons"]:
                p = {x["p"]: x["move_pct"] for x in h["percentiles"]}
                mark = "*" if h["insufficient"] else ""
                cells.append(f"h{h['horizon']} n={h['n']}{mark} p50={p.get(50, '—')}")
            lines.append(f"  {t['instrument_id']:7} " + " · ".join(cells))
    lines.append("* = datos insuficientes (menos de min_episodes)")
    return "\n".join(lines)


def main(argv: list[str]) -> int:
    save = "--guardar" in argv
    cfg = load_config((CONFIG / "whatif.toml").read_text())
    split = load_split_config((CONFIG / "data_split.toml").read_text())
    url = os.environ.get("DATABASE_URL")
    if not url:
        print("falta DATABASE_URL", file=sys.stderr)
        return 2
    refs: dict[str, SeriesRef] = {r.series_id: r for r in cfg.shock_series.values()}
    refs.update({t.series.series_id: t.series for t in cfg.targets})
    with psycopg.connect(url) as conn:
        obs = {sid: load_obs(conn, r) for sid, r in refs.items() if r in cfg.shock_series.values()}
        bars = {t.series.series_id: load_target(conn, t.series) for t in cfg.targets}
        oos: dict[str, datetime] = {}
        for sid in refs:
            starts = [o.start for o in obs[sid]] if sid in obs else [b.end for b in bars[sid]]
            if not starts:
                print(f"{sid}: sin datos guardados", file=sys.stderr)
                continue
            try:
                oos[sid] = plan(min(starts), max(starts), split).out_of_sample.start
            except SplitError as e:
                print(f"{sid}: sin período de investigación ({e})", file=sys.stderr)
        doc = build_report(cfg, obs, bars, oos, datetime.now(UTC))
        print(render(doc))
        if save:
            print("guardado" if insert_report(conn, doc) else "sin cambios: no se guardó")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
