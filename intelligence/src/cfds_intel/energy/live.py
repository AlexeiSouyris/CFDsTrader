"""Cuándo toca leer la API en vivo (ADR 0021 §4.1).

El día de cada informe, el primer intento va a la hora de publicación + `first_read_delay_minutes`
(10:31 ET, o la hora de la excepción + 1 minuto) y se reintenta a los `retry_minutes` de ese primer
intento. El cron corre cada `cron_period_minutes`: un intento se hace solo en la corrida que cae en
[hora del intento, hora del intento + período). Así no hace falta guardar estado entre corridas.
"""

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import datetime, timedelta

from cfds_intel.energy.config import EiaConfig
from cfds_intel.energy.schedule import Release, effective


@dataclass(frozen=True)
class Due:
    release: Release
    attempt: int  # 0 = primer intento
    last: bool  # último intento: si la semana no está, se avisa


def attempt_times(cfg: EiaConfig, release: Release) -> list[datetime]:
    first = release.scheduled_at + timedelta(minutes=cfg.first_read_delay_minutes)
    return [first] + [first + timedelta(minutes=m) for m in cfg.retry_minutes]


def due_reads(cfg: EiaConfig, releases: Sequence[Release], now: datetime) -> list[Due]:
    """Los informes con un intento de lectura que cae en esta corrida del cron."""
    period = timedelta(minutes=cfg.cron_period_minutes)
    out: list[Due] = []
    for (_, _), rel in sorted(effective(releases, now).items()):
        if rel.scheduled_at > now:
            continue
        times = attempt_times(cfg, rel)
        for i, t in enumerate(times):
            if t <= now < t + period:
                out.append(Due(rel, i, i == len(times) - 1))
    return out
