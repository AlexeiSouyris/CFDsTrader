"""Buques de la lista SDN de OFAC y su cruce con el AIS (ADR 0024, propuesta; #1048).

Adaptado de `server/sanctions.ts` de Tanker Tracker (MIT; ver THIRD_PARTY_NOTICES.md).

SDN.CSV no tiene encabezado. Columnas: ent_num, SDN_Name, SDN_Type, Program, Title, Call_Sign,
Vess_type, Tonnage, GRT, Vess_flag, Vess_owner, Remarks. `-0-` es vacío. Los buques tienen
SDN_Type = vessel y el IMO o el MMSI en Remarks («IMO 1234567», «MMSI 123456789»). Si el archivo
no trae ningún buque con identificador, se considera un formato distinto y se falla sin guardar.

Cruce: primero por IMO (no se reasigna); por MMSI solo si ninguno de los dos lados tiene un IMO
que lo contradiga (los MMSI se reasignan entre buques).
"""

import csv
import io
import re
import urllib.request
from dataclasses import dataclass
from datetime import UTC, datetime
from email.utils import parsedate_to_datetime

from cfds_intel.net import InsecureUrlError, tls_context
from cfds_intel.tankers.config import SanctionsConfig

IMO = re.compile(r"\bIMO (\d{7})\b")
MMSI = re.compile(r"\bMMSI (\d{9})\b")
COLUMNS = 12


class SanctionsError(RuntimeError):
    """La lista no se pudo leer o no tiene el formato esperado: no se guarda nada."""


@dataclass(frozen=True)
class SanctionedVessel:
    ent_num: int
    name: str
    programs: tuple[str, ...]
    vessel_type: str | None
    imo: int | None
    mmsi: str | None


def parse_sdn(text: str) -> list[SanctionedVessel]:
    out: list[SanctionedVessel] = []
    for row in csv.reader(io.StringIO(text)):
        if len(row) < COLUMNS or row[2].strip().lower() != "vessel":
            continue

        def value(i: int, r: list[str] = row) -> str | None:
            v = r[i].strip()
            return v if v and v != "-0-" else None

        remarks = value(11) or ""
        imo = IMO.search(remarks)
        mmsi = MMSI.search(remarks)
        if not imo and not mmsi:
            continue
        try:
            ent = int(row[0].strip())
        except ValueError as e:
            raise SanctionsError(f"ent_num no es un entero: {row[0]!r}") from e
        programs = tuple(
            p.strip("[] ") for p in re.split(r"\]\s*\[", value(3) or "") if p.strip("[] ")
        )
        out.append(
            SanctionedVessel(
                ent_num=ent,
                name=(value(1) or "?")[:200],
                programs=programs,
                vessel_type=value(6),
                imo=int(imo.group(1)) if imo else None,
                mmsi=mmsi.group(1) if mmsi else None,
            )
        )
    if not out:
        raise SanctionsError("la lista no trae ningún buque con IMO o MMSI: ¿cambió el formato?")
    return out


@dataclass(frozen=True)
class Matcher:
    by_imo: dict[int, SanctionedVessel]
    by_mmsi: dict[str, SanctionedVessel]

    @classmethod
    def of(cls, vessels: list[SanctionedVessel]) -> "Matcher":
        return cls(
            {v.imo: v for v in vessels if v.imo is not None},
            {v.mmsi: v for v in vessels if v.mmsi is not None},
        )

    def lookup(self, imo: int | None, mmsi: str) -> SanctionedVessel | None:
        if imo is not None and imo in self.by_imo:
            return self.by_imo[imo]
        hit = self.by_mmsi.get(mmsi)
        if hit is not None and (imo is None or hit.imo is None):
            return hit
        return None


def fetch_sdn(cfg: SanctionsConfig) -> tuple[str, datetime]:
    """Baja la lista. Devuelve el texto y la hora de publicación (`Last-Modified`, o la hora de
    lectura si no viene). Nunca se llama con `enabled = false`."""
    if not cfg.enabled:
        raise SanctionsError("sanctions.enabled = false: ADR 0024 sin aprobar")
    if not cfg.url.startswith("https://"):
        raise InsecureUrlError(f"solo https: {cfg.url!r}")
    req = urllib.request.Request(cfg.url, headers={"User-Agent": cfg.user_agent})  # noqa: S310 (solo https, validado arriba)
    try:
        with urllib.request.urlopen(req, timeout=cfg.timeout_secs, context=tls_context()) as resp:  # noqa: S310
            body: bytes = resp.read()
            last_modified = resp.headers.get("Last-Modified")
    except OSError as e:
        raise SanctionsError(f"OFAC no respondió: {e}") from e
    now = datetime.now(UTC)
    published = now
    if last_modified:
        try:
            published = min(parsedate_to_datetime(last_modified).astimezone(UTC), now)
        except (TypeError, ValueError):
            published = now
    return body.decode("utf-8", errors="replace"), published
