"""Base propia - SPX para llevar los niveles a US500 y ES (ADR 0026 §4). Es una ESTIMACIÓN.

La foto se toma antes de la apertura: el spot del SPX es el **cierre de contado anterior**
(`[basis] spot_close_local`, 16:00 ET, día hábil). La base usa el cierre de la vela propia de 15 m
que termina en esa hora (o hasta `max_lag_minutes` antes). Sin vela, no hay base. Un feriado de
EE. UU. sin vela propia a esa hora deja la base vacía (no se inventa).
"""

from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from decimal import Decimal

from cfds_intel.gex.config import BasisConfig, ScheduleConfig
from cfds_intel.utc import utc_z


@dataclass(frozen=True)
class Basis:
    """Una base de `gex_snapshot.v1`: nivel propio = nivel SPX + `basis`."""

    target: str
    basis: Decimal
    close: Decimal
    candle_end: datetime

    def to_contract(self) -> dict[str, str]:
        return {
            "target": self.target,
            "basis": str(self.basis),
            "close": str(self.close),
            "candle_end": utc_z(self.candle_end),
        }


def spot_at(retrieved_at: datetime, basis: BasisConfig, schedule: ScheduleConfig) -> datetime:
    """El último cierre de contado (día hábil, hora de Nueva York) antes de `retrieved_at`."""
    local = retrieved_at.astimezone(schedule.timezone)
    day = local.date()
    while True:
        close = datetime.combine(day, basis.spot_close_local, schedule.timezone)
        if day.weekday() < 5 and close < retrieved_at:
            return close.astimezone(UTC)
        day -= timedelta(days=1)


def compute_basis(
    target: str, spot: Decimal, candle: tuple[datetime, Decimal] | None
) -> Basis | None:
    """`candle` = (fin de la vela, cierre) o `None`."""
    if candle is None:
        return None
    end, close = candle
    return Basis(target, close - spot, close, end)
