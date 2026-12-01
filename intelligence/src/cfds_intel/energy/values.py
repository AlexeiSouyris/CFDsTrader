"""De los puntos de la API a filas `eia_weekly_value.v1`, sin mirar el futuro (ADR 0021 §3).

- **Semana nueva antes de hora:** si la API trae una semana cuya publicación, según el
  calendario, todavía no llegó, se **falla** sin guardar nada: el calendario está mal.
- **`first`:** la primera vez que se lee una semana, si es después de su publicación y antes de
  la publicación siguiente del mismo informe. Si no, `revised`.
- **Cambio de valor:** una semana ya guardada con otro valor es `revised`, con `released_at` =
  la última publicación del informe (normal o fuera de calendario) antes de leerla.
- **Sin publicación documentada** (`released_at` null): el valor se guarda para mostrar, pero no
  entra a ningún backtest (WPSR antes de agosto de 2011, WNGSR antes del calendario).
"""

from bisect import bisect_right
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime
from decimal import Decimal

from cfds_intel.energy.api import Point
from cfds_intel.energy.config import Series
from cfds_intel.energy.schedule import Release, effective
from cfds_intel.utc import utc_z


class LookAheadError(ValueError):
    """La API trajo un dato antes de su hora según el calendario: no se guarda nada."""


@dataclass(frozen=True)
class WeeklyValue:
    """Un documento de `eia_weekly_value.v1`."""

    series_id: str
    period_end: date
    value: Decimal
    unit: str
    vintage: str
    released_at: datetime | None
    retrieved_at: datetime
    source_url: str

    def to_contract(self) -> dict[str, str | None]:
        return {
            "series_id": self.series_id,
            "period_end": self.period_end.isoformat(),
            "value": format(self.value, "f"),
            "unit": self.unit,
            "vintage": self.vintage,
            "released_at": None if self.released_at is None else utc_z(self.released_at),
            "retrieved_at": utc_z(self.retrieved_at),
            "source_url": self.source_url,
        }


def build_values(
    series: Series,
    points: Sequence[Point],
    releases: Sequence[Release],
    stored: Mapping[date, Decimal],
    retrieved_at: datetime,
    source_url: str,
    *,
    history: bool = False,
) -> list[WeeklyValue]:
    """Filas nuevas de una serie. `releases` son todas las filas del calendario (cualquier
    informe); `stored`, el último valor guardado de cada semana de la serie. Con `history`, todo
    es `revised` (ADR 0021 §3.3.2: la carga del histórico da el valor vigente)."""
    if retrieved_at.tzinfo is None:
        raise ValueError("retrieved_at tiene que tener zona horaria")
    mine = [r for r in releases if r.report == series.report]
    normal = effective(mine, retrieved_at)
    # Todas las horas de publicación del informe ya conocidas, en orden (para el "siguiente").
    times = sorted(
        {r.scheduled_at for r in normal.values()}
        | {
            r.scheduled_at
            for r in mine
            if r.status == "out_of_cycle" and r.published_at <= retrieved_at
        }
    )
    out: list[WeeklyValue] = []
    for p in points:
        rel = normal.get((series.report, p.period_end))
        if rel is not None and rel.scheduled_at > retrieved_at:
            raise LookAheadError(
                f"{series.id}: la API ya trae la semana del {p.period_end}, que según el "
                f"calendario sale {utc_z(rel.scheduled_at)}. El calendario está mal: no se guarda."
            )
        prev = stored.get(p.period_end)
        if prev is not None and prev == p.value:
            continue
        if prev is None:
            released_at = None if rel is None else rel.scheduled_at
            vintage = "revised"
            if rel is not None and not history:
                i = bisect_right(times, rel.scheduled_at)
                following = times[i] if i < len(times) else None
                if following is None or retrieved_at < following:
                    vintage = "first"
        else:
            # Cambió el valor: lo trajo la última publicación del informe antes de leerlo.
            i = bisect_right(times, retrieved_at)
            last = times[i - 1] if i else None
            released_at = None if rel is None or last is None else max(last, rel.scheduled_at)
            vintage = "revised"
        out.append(
            WeeklyValue(
                series.id,
                p.period_end,
                p.value,
                series.unit,
                vintage,
                released_at,
                retrieved_at.astimezone(UTC),
                source_url,
            )
        )
    return out
