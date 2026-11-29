"""GDELT 2.0 (ADR 0020, #876) con archivos sintéticos: los datos son inventados.

Cubre lo que pide el ADR: huecos, MD5 distinto, `Last-Modified` tardío, `DATEADDED` distinto de la
hora del lote, filas sin título y campos de personas descartados. Más la descarga respetuosa.
"""

import itertools
import json
from datetime import UTC, datetime, timedelta
from email.utils import parsedate_to_datetime

import pytest
from gdelt_fixtures import (
    AUTHOR,
    CFG,
    PERSON,
    QUOTE,
    ROOT,
    FakeServer,
    event_row,
    fixed,
    gkg_row,
    listing_line,
    lm_header,
    zipped,
)
from jsonschema import Draft202012Validator

from cfds_intel.gdelt.config import GdeltConfigError, load_config
from cfds_intel.gdelt.fetch import BlockedError
from cfds_intel.gdelt.ingest import fetch_file, floor_batch
from cfds_intel.gdelt.parse import (
    BatchMismatchError,
    ListedFile,
    Times,
    UnreadableFileError,
    file_name,
    parse_articles,
    parse_events,
    parse_listing,
    unzip_single,
)

B = datetime(2026, 11, 29, 21, 0, tzinfo=UTC)
TIMES = Times(B, B, B + timedelta(minutes=20))


def schema(name: str) -> Draft202012Validator:
    return Draft202012Validator(json.loads((ROOT / "contracts" / name).read_text()))


# --- configuración ---------------------------------------------------------------------------


def test_repo_config_is_valid() -> None:
    assert CFG.base_url == "https://data.gdeltproject.org/gdeltv2/"
    assert CFG.min_interval_secs >= 1
    assert CFG.backfill_days == 7
    assert "ECON_CENTRALBANK" in CFG.themes
    assert CFG.root_codes == {"13", "15", "16", "17", "18", "19", "20"}


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ("translation = false", "translation = true"),
        ("min_interval_secs = 1.0", "min_interval_secs = 0.5"),
        ('base_url = "https://data.gdeltproject.org/gdeltv2/"', 'base_url = "http://x.org/"'),
        (
            'user_agent = "cfds-intel/0.1 (automated data reader)"',
            'user_agent = "bot (me@example.com)"',
        ),
    ],
)
def test_config_rejects(old: str, new: str) -> None:
    text = (ROOT / "config" / "gdelt.toml").read_text()
    assert old in text
    with pytest.raises(GdeltConfigError):
        load_config(text.replace(old, new))


# --- listas ----------------------------------------------------------------------------------


def test_listing_keeps_events_and_gkg_only() -> None:
    text = (
        "e/gdeltv2/20261129204500.gkg.csv.zip\n"  # línea cortada de un pedido parcial
        "29027 dc3946023c85f478154bdb069e630a74 "
        "http://data.gdeltproject.org/gdeltv2/20261129210000.export.CSV.zip\n"
        "49296 2965ef09d409b2068d8f3907dff73967 "
        "http://data.gdeltproject.org/gdeltv2/20261129210000.mentions.CSV.zip\n"
        "2878679 fccdb8699aba03426fc0a01a3189eb07 "
        "http://data.gdeltproject.org/gdeltv2/20261129210000.gkg.csv.zip\n"
        "1 fccdb8699aba03426fc0a01a3189eb07 "
        "http://data.gdeltproject.org/gdeltv2/20261129210700.gkg.csv.zip\n"  # no alineado
    )
    got = parse_listing(text)
    assert [(f.batch_at, f.kind, f.size) for f in got] == [
        (B, "export", 29027),
        (B, "gkg", 2878679),
    ]


# --- Events ----------------------------------------------------------------------------------


def test_events_filter_and_drop_person_names() -> None:
    raw = "\n".join(
        [
            event_row(B, 1),
            event_row(B, 2, is_root="0"),  # no es evento raíz
            event_row(B, 3, root="04", code="040", base="040"),  # consulta: no es conflicto
            event_row(B, 4, num_articles="0"),  # bajo el mínimo
            event_row(B, 5)[:-30],  # columnas de menos: fila rota
            event_row(B, 6, goldstein="abc"),  # número roto
            event_row(B, 7, action_country="", actor1_country=""),
        ]
    ).encode()
    read, events = parse_events(raw, TIMES, CFG)
    assert read == 7
    assert [e.global_event_id for e in events] == [1, 7]
    e = events[0]
    assert (e.event_root_code, e.quad_class, e.num_articles) == ("18", 4, 8)
    assert (e.actor1_country_code, e.actor1_type1_code, e.action_country_code) == (
        "USA",
        "GOV",
        "UP",
    )
    assert events[1].action_country_code is None and events[1].actor1_country_code is None
    v = schema("gdelt_event.v1.schema.json")
    for ev in events:
        doc = ev.to_contract()
        assert not list(v.iter_errors(doc)), doc
        assert PERSON.upper() not in json.dumps(doc)


def test_events_dateadded_must_match_batch() -> None:
    raw = (event_row(B, 1) + "\n" + event_row(B, 2, dateadded="20261129204500")).encode()
    with pytest.raises(BatchMismatchError):
        parse_events(raw, TIMES, CFG)


# --- GKG -------------------------------------------------------------------------------------


def test_articles_filter_title_and_no_personal_fields() -> None:
    raw = "\n".join(
        [
            gkg_row(B, 1),
            gkg_row(B, 2, themes="SPORTS;TAX_FNCACT"),  # sin temas de la lista
            gkg_row(B, 3, extras="<PAGE_AUTHORS>x</PAGE_AUTHORS>"),  # sin título
            gkg_row(B, 4, extras="<PAGE_TITLE>  </PAGE_TITLE>"),  # título vacío
            gkg_row(B, 5, id=f"{B:%Y%m%d%H%M%S}-T5"),  # traducida
            gkg_row(B, 6, tone="1,2"),  # tono roto
        ]
    ).encode()
    read, arts = parse_articles(raw, TIMES, CFG)
    assert read == 6
    assert [a.gkg_record_id.split("-")[1] for a in arts] == ["1", "3", "4", "T5"]
    a = arts[0]
    assert a.title == "Fed holds rates & signals patience"
    assert a.themes == ("ECON_CENTRALBANK", "ECON_INFLATION")
    assert a.countries == ("UP", "US")
    assert (str(a.tone), a.word_count, a.translated) == ("-1.5", 640, False)
    assert arts[1].title is None and arts[2].title is None
    assert arts[3].translated is True
    v = schema("gdelt_article.v1.schema.json")
    for art in arts:
        doc = art.to_contract()
        assert not list(v.iter_errors(doc)), doc
        text = json.dumps(doc)
        for personal in (PERSON, PERSON.lower(), QUOTE, AUTHOR, "Federal Reserve"):
            assert personal not in text


@pytest.mark.parametrize(
    "over",
    [{"date": "20261129204500"}, {"id": "20261129204500-1"}, {"id": "garbage"}],
)
def test_articles_batch_time_must_match(over: dict[str, str]) -> None:
    raw = (gkg_row(B, 1) + "\n" + gkg_row(B, 2, **over)).encode()
    with pytest.raises(BatchMismatchError):
        parse_articles(raw, TIMES, CFG)


def test_unzip_rejects_non_zip_and_oversize() -> None:
    with pytest.raises(UnreadableFileError):
        unzip_single(b"<html>challenge</html>", CFG.max_unzipped_bytes)
    with pytest.raises(UnreadableFileError):
        unzip_single(zipped("x.csv.zip", ["a" * 2000]), 1000)


# --- un archivo de punta a punta (sin base) --------------------------------------------------


def _serve(kind: str, lines: list[str], lm: datetime | None) -> tuple[FakeServer, ListedFile]:
    srv = FakeServer()
    name = file_name(B, kind)
    body = zipped(name, lines)
    srv.put(name, body, last_modified=lm)
    (listed,) = parse_listing(listing_line(B, kind, body))
    return srv, listed


NOW = B + timedelta(minutes=21)


def test_available_at_is_batch_time_when_published_early() -> None:
    srv, listed = _serve("export", [event_row(B, 1)], B - timedelta(minutes=11))
    res = fetch_file(srv.http(), CFG, B, "export", listed, fixed(NOW))
    assert res.record.status == "ok"
    assert res.record.available_at == B
    assert res.events[0].available_at == B
    assert res.events[0].retrieved_at == NOW


def test_late_last_modified_moves_available_at() -> None:
    late = parsedate_to_datetime(lm_header(B + timedelta(hours=3)))
    srv, listed = _serve("gkg", [gkg_row(B, 1)], late)
    res = fetch_file(srv.http(), CFG, B, "gkg", listed, fixed(NOW))
    assert res.record.available_at == late
    assert res.articles[0].available_at == late
    assert res.articles[0].batch_at == B


def test_without_last_modified_available_from_retrieval() -> None:
    srv, listed = _serve("export", [event_row(B, 1)], None)
    res = fetch_file(srv.http(), CFG, B, "export", listed, fixed(NOW))
    assert res.record.available_at == NOW


def test_md5_mismatch_saves_nothing() -> None:
    srv, listed = _serve("export", [event_row(B, 1)], B)
    bad = ListedFile(listed.batch_at, listed.kind, listed.size, "0" * 32)
    res = fetch_file(srv.http(), CFG, B, "export", bad, fixed(NOW))
    assert res.record.status == "md5_mismatch"
    assert res.record.available_at is None and res.events == []


def test_size_mismatch_saves_nothing() -> None:
    srv, listed = _serve("export", [event_row(B, 1)], B)
    bad = ListedFile(listed.batch_at, listed.kind, listed.size + 1, listed.md5)
    assert fetch_file(srv.http(), CFG, B, "export", bad, fixed(NOW)).record.status == (
        "md5_mismatch"
    )


def test_dateadded_mismatch_marks_batch_invalid() -> None:
    srv, listed = _serve("export", [event_row(B, 1, dateadded="20261129204500")], B)
    res = fetch_file(srv.http(), CFG, B, "export", listed, fixed(NOW))
    assert res.record.status == "invalid" and res.events == []
    assert "DATEADDED" in (res.record.detail or "")


def test_404_is_a_gap() -> None:
    srv = FakeServer()
    listed = ListedFile(B, "gkg", 10, "0" * 32)
    res = fetch_file(srv.http(), CFG, B, "gkg", listed, fixed(NOW))
    assert (res.record.status, res.record.http_status) == ("missing", 404)


def test_unlisted_is_a_gap_without_request() -> None:
    srv = FakeServer()
    res = fetch_file(srv.http(), CFG, B, "gkg", None, fixed(NOW))
    assert res.record.status == "missing"
    assert srv.calls == []


@pytest.mark.parametrize(
    ("status", "ctype"), [(403, "text/plain"), (429, "text/plain"), (200, "text/html")]
)
def test_blocked_stops_without_retry(status: int, ctype: str) -> None:
    srv = FakeServer()
    name = file_name(B, "export")
    srv.put(name, b"<html></html>", status=status, content_type=ctype)
    http = srv.http()
    with pytest.raises(BlockedError):
        fetch_file(http, CFG, B, "export", ListedFile(B, "export", 1, "0" * 32), fixed(NOW))
    assert srv.calls == [name]


def test_server_errors_retry_with_growing_wait_then_error() -> None:
    srv = FakeServer()
    name = file_name(B, "export")
    srv.put(name, b"", status=503, content_type="text/plain")
    res = fetch_file(srv.http(), CFG, B, "export", ListedFile(B, "export", 1, "0" * 32), fixed(NOW))
    assert res.record.status == "error"
    assert len(srv.calls) == CFG.max_retries + 1
    backoffs = [s for s in srv.sleeps if s >= CFG.retry_backoff_secs]
    assert backoffs == sorted(backoffs) and len(backoffs) == CFG.max_retries


def test_requests_are_spaced_at_least_one_second() -> None:
    srv = FakeServer()
    http = srv.http()
    stamps: list[float] = []
    orig = srv.opener

    def timed(req, timeout):  # type: ignore[no-untyped-def]
        stamps.append(srv.t)
        return orig(req, timeout)

    http._opener = timed
    for _ in range(4):
        http.get("lastupdate.txt")
    gaps = [b - a for a, b in itertools.pairwise(stamps)]
    assert all(g >= CFG.min_interval_secs - 1e-9 for g in gaps), gaps


def test_floor_batch() -> None:
    assert floor_batch(datetime(2026, 11, 29, 21, 14, 59, 9, tzinfo=UTC)) == B
