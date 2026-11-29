"""Filas y archivos sintéticos de GDELT 2.0 para los tests: los datos son inventados.

Las filas tienen el formato real (61 columnas en Events, 27 en el GKG 2.1) y nombres de personas,
citas y autores inventados, para comprobar que nunca llegan a una fila guardada.
"""

import hashlib
import io
import urllib.request
import zipfile
from collections.abc import Callable
from datetime import datetime, timedelta
from email.utils import format_datetime
from pathlib import Path

from cfds_intel.gdelt.config import GdeltConfig, load_config
from cfds_intel.gdelt.fetch import Http, Response
from cfds_intel.gdelt.parse import file_name

ROOT = Path(__file__).resolve().parents[2]
CFG = load_config((ROOT / "config" / "gdelt.toml").read_text())

PERSON = "Zebulon Quixote"
QUOTE = "this is a made up quote"
AUTHOR = "Ophelia Inventada"


def stamp(ts: datetime) -> str:
    return f"{ts:%Y%m%d%H%M%S}"


def event_row(batch_at: datetime, event_id: int, **over: str) -> str:
    f = [""] * 61
    f[0] = str(event_id)
    f[1] = f"{batch_at:%Y%m%d}"
    f[5], f[6], f[7], f[12] = "USAGOV", PERSON.upper(), "USA", "GOV"
    f[15], f[16], f[17], f[22] = "RUSMIL", "ANOTHER " + PERSON.upper(), "RUS", "MIL"
    f[25], f[26], f[27], f[28], f[29] = "1", "1831", "183", "18", "4"
    f[30], f[31], f[32], f[33], f[34] = "-9.5", "10", "2", "8", "-4.25"
    f[36], f[53], f[56], f[57] = "Kyiv, Ukraine", "UP", "50.45", "30.52"
    f[59] = stamp(batch_at)
    f[60] = "https://example.com/news/1"
    names = {
        "is_root": 25, "code": 26, "base": 27, "root": 28, "num_articles": 33, "dateadded": 59,
        "goldstein": 30, "action_country": 53, "actor1_country": 7,
    }  # fmt: skip
    for k, v in over.items():
        f[names[k]] = v
    return "\t".join(f)


def gkg_row(batch_at: datetime, n: int, **over: str) -> str:
    f = [""] * 27
    f[0] = f"{stamp(batch_at)}-{n}"
    f[1] = stamp(batch_at)
    f[2], f[3], f[4] = "1", "example.com", f"https://example.com/a/{n}"
    f[7] = "ECON_CENTRALBANK;TAX_FNCACT;ECON_INFLATION;LEADER"
    f[10] = (
        "1#United States#US#US##39.8#-98.5#US#10;"
        "4#Kyiv, Kyyiv, Misto, Ukraine#UP#UP12##50.4#30.5#-1#20"
    )
    f[11] = PERSON.lower()
    f[12] = f"{PERSON},55"
    f[15] = "-1.5,2.25,3.75,6,20.1,0.5,640"
    f[22] = f"10|20|said|{QUOTE}"
    f[23] = f"{PERSON},55;Federal Reserve,80"
    f[26] = (
        f"<PAGE_AUTHORS>{AUTHOR}</PAGE_AUTHORS><PAGE_PRECISEPUBTIMESTAMP>20000101000000"
        "</PAGE_PRECISEPUBTIMESTAMP><PAGE_TITLE>Fed holds rates &amp; signals patience</PAGE_TITLE>"
    )
    names = {"id": 0, "date": 1, "themes": 7, "extras": 26, "tone": 15, "domain": 3}
    for k, v in over.items():
        f[names[k]] = v
    return "\t".join(f)


def zipped(name: str, lines: list[str]) -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
        zf.writestr(name.removesuffix(".zip"), ("\n".join(lines) + "\n").encode())
    return buf.getvalue()


def listing_line(batch_at: datetime, kind: str, body: bytes) -> str:
    md5 = hashlib.md5(body).hexdigest()  # noqa: S324
    return f"{len(body)} {md5} http://data.gdeltproject.org/gdeltv2/{file_name(batch_at, kind)}"


class FakeServer:
    """Respuestas por nombre de archivo; cuenta pedidos y pausas."""

    def __init__(self) -> None:
        self.files: dict[str, Response] = {}
        self.calls: list[str] = []
        self.sleeps: list[float] = []
        self.t = 0.0

    def put(
        self,
        name: str,
        body: bytes,
        status: int = 200,
        last_modified: datetime | None = None,
        content_type: str = "application/zip",
    ) -> None:
        self.files[name] = Response(status, body, last_modified, content_type)

    def opener(self, req: urllib.request.Request, timeout: int) -> Response:
        name = req.full_url.removeprefix(CFG.base_url)
        self.calls.append(name)
        self.t += 0.1
        return self.files.get(name, Response(404, b"", None, "text/plain"))

    def sleep(self, secs: float) -> None:
        self.sleeps.append(secs)
        self.t += secs

    def http(self, cfg: GdeltConfig = CFG) -> Http:
        return Http(cfg, self.opener, self.sleep, lambda: self.t)


def lm_header(ts: datetime) -> str:
    return format_datetime(ts, usegmt=True)


def fixed(ts: datetime) -> Callable[[], datetime]:
    return lambda: ts


def ticking(start: datetime) -> Callable[[], datetime]:
    """Reloj que avanza 1 ms por lectura, como el real: cada intento tiene su `retrieved_at`."""
    state = {"t": start}

    def now() -> datetime:
        state["t"] += timedelta(milliseconds=1)
        return state["t"]

    return now
