"""Hechos del brief diario (#1122): lo que se sabía en la base a la hora del brief, con su fuente.

Cada hecho es un texto corto en español con los números tal como están guardados, la tabla y la
fila de donde sale, y desde cuándo se sabía. Nada mira el futuro: cada consulta pide
`published_at`/`available_at`/`seen_at`/`computed_at` ≤ la hora del brief, y las velas, cerradas.

Lo único que se calcula acá es la variación nocturna en % entre dos cierres guardados (Decimal,
dos decimales): es una resta entre dos datos, no un indicador.
"""

import tomllib
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime, time, timedelta
from decimal import Decimal
from pathlib import Path
from typing import Any

import psycopg

from cfds_intel.llm.config import LlmConfigError

TIMEFRAMES = {"15m": timedelta(minutes=15), "1h": timedelta(hours=1)}
KINDS = ("overnight", "calendar", "news", "chokepoint", "conflict", "eia", "vix", "treasury")
EIA_UNITS = {
    "thousand_barrels": "miles de barriles",
    "thousand_barrels_per_day": "miles de barriles por día",
    "bcf": "bcf",
    "percent": "%",
}
STATES = {
    "normal": "normal",
    "reducido": "tránsito reducido",
    "casi_cerrado": "casi cerrado",
    "sin_datos": "sin datos",
}
IMPACTS = {"high": "alto", "medium": "medio", "low": "bajo"}
# Una vela más vieja que esto no cuenta como "nocturna".
MAX_CANDLE_AGE = timedelta(hours=72)


@dataclass(frozen=True)
class Fact:
    kind: str
    text: str
    source: str
    key: str
    as_of: datetime


@dataclass(frozen=True)
class BriefConfig:
    not_before: time
    max_attempts: int
    max_chars: int
    min_sentences: int
    overnight_from: time
    timeframe: str
    instruments: tuple[str, ...]
    calendar_impacts: tuple[str, ...]
    calendar_max: int
    news_sources: tuple[str, ...]
    news_hours: int
    news_max: int
    treasury_tenors: tuple[str, ...]
    eia_series: tuple[tuple[str, str], ...]
    conflict_spike_ratio: Decimal
    conflict_spike_min: int
    panels: dict[str, str]
    chokepoint_names: dict[str, str]


def _hhmm(v: object, key: str) -> time:
    try:
        return time.fromisoformat(str(v))
    except ValueError as e:
        raise LlmConfigError(f"brief.{key} tiene que ser HH:MM") from e


def _strs(b: dict[str, Any], key: str) -> tuple[str, ...]:
    v = b.get(key)
    if not isinstance(v, list) or not v or not all(isinstance(s, str) and s for s in v):
        raise LlmConfigError(f"brief.{key} tiene que ser una lista de textos")
    return tuple(v)


def _int(b: dict[str, Any], key: str, low: int, high: int) -> int:
    v = b.get(key)
    if not isinstance(v, int) or isinstance(v, bool) or not low <= v <= high:
        raise LlmConfigError(f"brief.{key} tiene que ser un entero entre {low} y {high}")
    return v


def brief_config(raw: dict[str, Any], chokepoints_toml: str) -> BriefConfig:
    """`[brief]` de `config/llm.toml` + nombres de `config/chokepoints.toml`."""
    b = raw.get("brief")
    if not isinstance(b, dict):
        raise LlmConfigError("falta [brief] en config/llm.toml")
    tf = b.get("overnight_timeframe")
    if tf not in TIMEFRAMES:
        raise LlmConfigError(f"brief.overnight_timeframe: uno de {sorted(TIMEFRAMES)}")
    impacts = _strs(b, "calendar_impacts")
    if not set(impacts) <= set(IMPACTS):
        raise LlmConfigError("brief.calendar_impacts: high, medium o low")
    series = b.get("eia_series")
    if not isinstance(series, list) or not all(
        isinstance(s, dict) and isinstance(s.get("id"), str) and isinstance(s.get("name"), str)
        for s in series
    ):
        raise LlmConfigError("brief.eia_series: lista de { id, name }")
    panels = b.get("panels")
    if not isinstance(panels, dict) or set(panels) != set(KINDS):
        raise LlmConfigError(f"[brief.panels] tiene que tener exactamente {list(KINDS)}")
    ratio_raw = b.get("conflict_spike_ratio")
    if not isinstance(ratio_raw, str) or Decimal(ratio_raw) <= 1:
        raise LlmConfigError('brief.conflict_spike_ratio: texto decimal > 1, como "1.5"')
    names = {
        str(c["id"]): str(c["name"])
        for c in tomllib.loads(chokepoints_toml).get("chokepoint", [])
        if isinstance(c, dict) and "id" in c and "name" in c
    }
    return BriefConfig(
        not_before=_hhmm(b.get("not_before_utc"), "not_before_utc"),
        max_attempts=_int(b, "max_attempts", 1, 10),
        max_chars=_int(b, "max_chars", 300, 20000),
        min_sentences=_int(b, "min_sentences", 1, 50),
        overnight_from=_hhmm(b.get("overnight_from_utc"), "overnight_from_utc"),
        timeframe=str(tf),
        instruments=_strs(b, "instruments"),
        calendar_impacts=impacts,
        calendar_max=_int(b, "calendar_max", 1, 100),
        news_sources=_strs(b, "news_sources"),
        news_hours=_int(b, "news_hours", 1, 168),
        news_max=_int(b, "news_max", 0, 50),
        treasury_tenors=_strs(b, "treasury_tenors"),
        eia_series=tuple((s["id"], s["name"]) for s in series),
        conflict_spike_ratio=Decimal(ratio_raw),
        conflict_spike_min=_int(b, "conflict_spike_min", 1, 1_000_000),
        panels={str(k): str(v) for k, v in panels.items()},
        chokepoint_names=names,
    )


def load_brief_config(raw: dict[str, Any], chokepoints_path: Path) -> BriefConfig:
    return brief_config(raw, chokepoints_path.read_text(encoding="utf-8"))


def num(d: Decimal) -> str:
    """Decimal sin ceros de más ni notación exponencial: `Decimal("23.810000")` → `23.81`."""
    s = format(d.normalize(), "f")
    return "0" if s in ("-0", "") else s


def utc(ts: datetime) -> str:
    return ts.astimezone(UTC).strftime("%d-%m %H:%M")


def pct_change(before: Decimal, after: Decimal) -> Decimal:
    if before == 0:
        raise ZeroDivisionError("cierre previo en cero")
    return ((after - before) / before * 100).quantize(Decimal("0.01"))


def overnight(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    step = TIMEFRAMES[cfg.timeframe]
    out: list[Fact] = []
    q = (
        "SELECT start_at, close FROM candles WHERE instrument_id = %s AND timeframe = %s "
        "AND start_at + %s <= %s ORDER BY start_at DESC LIMIT 1"
    )
    for inst in cfg.instruments:
        last = conn.execute(q, (inst, cfg.timeframe, step, now)).fetchone()
        if last is None or now - (last[0] + step) > MAX_CANDLE_AGE:
            continue
        last_close_at = last[0] + step
        ref_at = datetime.combine(
            last_close_at.astimezone(UTC).date() - timedelta(days=1), cfg.overnight_from, UTC
        )
        prev = conn.execute(q, (inst, cfg.timeframe, step, ref_at)).fetchone()
        if prev is None or prev[1] == 0:
            continue
        change = pct_change(prev[1], last[1])
        sign = "+" if change > 0 else ""
        out.append(
            Fact(
                "overnight",
                f"{inst}: cierre {num(prev[1])} (vela cerrada a las {utc(prev[0] + step)} UTC) y "
                f"cierre {num(last[1])} (vela cerrada a las {utc(last_close_at)} UTC), "
                f"variación {sign}{num(change)} %.",
                "candles",
                f"{inst}/{cfg.timeframe}/{last[0].astimezone(UTC).isoformat()}",
                last_close_at,
            )
        )
    return out


def calendar(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    end = datetime.combine(now.astimezone(UTC).date() + timedelta(days=1), time(0), UTC)
    rows = conn.execute(
        """
        SELECT e.scheduled_at, e.country, e.event, e.impact, e.published_at,
               est.forecast_raw, est.previous_raw
        FROM (
            SELECT DISTINCT ON (source, event, country, scheduled_at)
                   source, event, country, scheduled_at, impact, published_at
            FROM economic_events
            WHERE scheduled_at >= %(now)s AND scheduled_at < %(end)s
              AND published_at <= %(now)s AND impact = ANY(%(impacts)s)
            ORDER BY source, event, country, scheduled_at,
                     CASE impact WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END
        ) e
        LEFT JOIN LATERAL (
            SELECT forecast_raw, previous_raw FROM calendar_estimates c
            WHERE c.source = e.source AND c.event = e.event AND c.country = e.country
              AND c.scheduled_at = e.scheduled_at AND c.seen_at <= %(now)s
            ORDER BY c.seen_at DESC LIMIT 1
        ) est ON true
        ORDER BY e.scheduled_at, e.country, e.event
        LIMIT %(max)s
        """,
        {"now": now, "end": end, "impacts": list(cfg.calendar_impacts), "max": cfg.calendar_max},
    ).fetchall()
    out = []
    for at, country, event, impact, published, forecast, previous in rows:
        est = (
            f"previsión {forecast or 'sin dato'}, anterior {previous or 'sin dato'}"
            if forecast or previous
            else "sin previsión"
        )
        out.append(
            Fact(
                "calendar",
                f"Hoy a las {at.astimezone(UTC):%H:%M} UTC, {country}: {event} "
                f"(impacto {IMPACTS.get(impact, impact)}); {est}.",
                "economic_events",
                f"{country}/{event}/{at.astimezone(UTC).isoformat()}",
                published,
            )
        )
    return out


def news(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    rows = conn.execute(
        "SELECT source, item_id, title, published_at, retrieved_at FROM news_items "
        "WHERE source = ANY(%s) AND published_at > %s AND published_at <= %s "
        "AND retrieved_at <= %s ORDER BY published_at DESC LIMIT %s",
        (
            list(cfg.news_sources),
            now - timedelta(hours=cfg.news_hours),
            now,
            now,
            cfg.news_max,
        ),
    ).fetchall()
    names = {"fed": "Reserva Federal", "ecb": "BCE"}
    return [
        Fact(
            "news",
            f"{names.get(src, src)} ({utc(pub)} UTC): «{title.strip()}».",
            "news_items",
            f"{src}/{item}",
            max(pub, got),
        )
        for src, item, title, pub, got in rows
    ]


def chokepoints(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    rows = conn.execute(
        "SELECT DISTINCT ON (chokepoint_id) chokepoint_id, computed_at, state "
        "FROM chokepoint_ais_status WHERE computed_at <= %s AND computed_at > %s "
        "ORDER BY chokepoint_id, computed_at DESC",
        (now, now - timedelta(hours=24)),
    ).fetchall()
    if not rows:
        return []
    by_state: dict[str, list[str]] = {}
    for cid, _, state in rows:
        by_state.setdefault(state, []).append(cfg.chokepoint_names.get(cid, cid))
    parts = [f"{STATES.get(s, s)}: {', '.join(sorted(n))}" for s, n in sorted(by_state.items())]
    last = max(r[1] for r in rows)
    return [
        Fact(
            "chokepoint",
            f"Estado AIS de los pasos estrechos (calculado a las {utc(last)} UTC): "
            f"{'; '.join(parts)}.",
            "chokepoint_ais_status",
            last.astimezone(UTC).isoformat(),
            last,
        )
    ]


def conflict(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    latest = conn.execute(
        "SELECT DISTINCT ON (chokepoint_id) chokepoint_id, computed_at, window_days, n_events "
        "FROM chokepoint_conflict_counts WHERE computed_at <= %s AND computed_at > %s "
        "ORDER BY chokepoint_id, computed_at DESC",
        (now, now - timedelta(hours=24)),
    ).fetchall()
    out = []
    for cid, at, window, n in latest:
        prev = conn.execute(
            "SELECT n_events FROM chokepoint_conflict_counts WHERE chokepoint_id = %s "
            "AND window_days = %s AND computed_at <= %s ORDER BY computed_at DESC LIMIT 1",
            (cid, window, at - timedelta(hours=23)),
        ).fetchone()
        if prev is None or n < cfg.conflict_spike_min or n < cfg.conflict_spike_ratio * prev[0]:
            continue
        name = cfg.chokepoint_names.get(cid, cid)
        out.append(
            Fact(
                "conflict",
                f"Pico de eventos de conflicto de GDELT cerca de {name} (ventana de {window} "
                f"días): {n} a las {utc(at)} UTC y {prev[0]} unas 24 h antes.",
                "chokepoint_conflict_counts",
                f"{cid}/{at.astimezone(UTC).isoformat()}",
                at,
            )
        )
    return out


def eia(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    out = []
    for sid, name in cfg.eia_series:
        rows = conn.execute(
            "SELECT DISTINCT ON (period_end) period_end, value, unit, released_at "
            "FROM eia_weekly_values WHERE series_id = %s AND released_at <= %s "
            "ORDER BY period_end DESC, released_at DESC LIMIT 2",
            (sid, now),
        ).fetchall()
        if not rows:
            continue
        end, value, unit, released = rows[0]
        prev = f" (semana anterior: {num(rows[1][1])})" if len(rows) > 1 else ""
        out.append(
            Fact(
                "eia",
                f"{name}: {num(value)} {EIA_UNITS.get(unit, unit)} en la semana al "
                f"{end:%d-%m-%Y}{prev}; publicado el {utc(released)} UTC.",
                "eia_weekly_values",
                f"{sid}/{end.isoformat()}",
                released,
            )
        )
    end_day = datetime.combine(now.astimezone(UTC).date() + timedelta(days=1), time(0), UTC)
    for report, at, published in conn.execute(
        "SELECT DISTINCT report, scheduled_at, published_at FROM eia_releases "
        "WHERE status = 'scheduled' AND scheduled_at >= %s AND scheduled_at < %s "
        "AND published_at <= %s ORDER BY scheduled_at",
        (now, end_day, now),
    ).fetchall():
        out.append(
            Fact(
                "eia",
                f"Hoy a las {at.astimezone(UTC):%H:%M} UTC está programado el informe semanal de "
                f"la EIA {report.upper()}.",
                "eia_releases",
                f"{report}/{at.astimezone(UTC).isoformat()}",
                published,
            )
        )
    return out


def _two_days(rows: Sequence[tuple[date, Decimal, datetime]]) -> tuple[str, datetime] | None:
    if not rows:
        return None
    d, v, pub = rows[0]
    prev = f" (anterior {num(rows[1][1])} el {rows[1][0]:%d-%m-%Y})" if len(rows) > 1 else ""
    return f"{num(v)} el {d:%d-%m-%Y}{prev}", pub


def vix(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    rows = conn.execute(
        "SELECT ref_date, close, published_at FROM vix_daily WHERE published_at <= %s "
        "ORDER BY ref_date DESC LIMIT 2",
        (now,),
    ).fetchall()
    got = _two_days(rows)
    if got is None:
        return []
    return [Fact("vix", f"VIX: cierre {got[0]}.", "vix_daily", rows[0][0].isoformat(), got[1])]


def treasury(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    out = []
    for tenor in cfg.treasury_tenors:
        rows = conn.execute(
            "SELECT ref_date, yield_pct, published_at FROM treasury_yields "
            "WHERE tenor = %s AND published_at <= %s ORDER BY ref_date DESC LIMIT 2",
            (tenor, now),
        ).fetchall()
        got = _two_days(rows)
        if got is not None:
            out.append(
                Fact(
                    "treasury",
                    f"Rendimiento del Tesoro de EE.UU. a {tenor} (%): {got[0]}.",
                    "treasury_yields",
                    f"{tenor}/{rows[0][0].isoformat()}",
                    got[1],
                )
            )
    return out


GATHERERS = (overnight, calendar, news, chokepoints, conflict, eia, vix, treasury)


def gather(conn: psycopg.Connection[Any], now: datetime, cfg: BriefConfig) -> list[Fact]:
    """Todos los hechos, en orden fijo. Una fuente vacía no aporta nada (no es un error)."""
    facts: list[Fact] = []
    for g in GATHERERS:
        facts.extend(g(conn, now, cfg))
    return facts
