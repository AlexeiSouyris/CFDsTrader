"""Bajador de ticks de Databento (#1082) con un cliente falso: sin red, sin key y sin gastar."""

from dataclasses import replace
from datetime import UTC, datetime
from decimal import Decimal
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from cfds_intel.databento.bars import BudgetError, DatabentoError
from cfds_intel.databento.ticks import (
    CONFIG,
    LEDGER,
    ConfigError,
    TicksConfig,
    check_cap,
    estimate,
    file_name,
    load_config,
    read_ledger,
    run,
)

TEXT = CONFIG.read_text()
NOW = datetime(2026, 12, 1, 12, 0, tzinfo=UTC)


class Fake:
    """Cliente falso: `get_cost` fijo por esquema y `get_range` que escribe bytes al `path`."""

    def __init__(self, costs: dict[str, float]) -> None:
        self.costs = costs
        self.cost_calls: list[dict[str, Any]] = []
        self.range_calls: list[dict[str, Any]] = []
        self.metadata = SimpleNamespace(get_cost=self._cost)
        self.timeseries = SimpleNamespace(get_range=self._range)

    def _cost(self, **kw: Any) -> float:
        self.cost_calls.append(kw)
        return self.costs[kw["schema"]]

    def _range(self, **kw: Any) -> None:
        self.range_calls.append(kw)
        Path(kw["path"]).write_bytes(b"\x28\xb5\x2f\xfd" + b"x" * 10)


def cfg(tmp_path: Path) -> TicksConfig:
    return replace(load_config(TEXT), out_dir=tmp_path)


def test_repo_config_is_valid_and_before_oos() -> None:
    c = load_config(TEXT)
    assert c.max_usd == Decimal("10")
    assert c.schemas == ("trades", "tbbo")
    assert c.end <= c.oos_from
    assert c.symbol == "ES.c.0"


@pytest.mark.parametrize(
    ("old", "new"),
    [
        ('max_usd = "10"', "max_usd = 10"),
        ('max_usd = "10"', 'max_usd = "-1"'),
        ('end = "2024-03-23"', 'end = "2025-11-02"'),
        ('end = "2024-03-23"', 'end = "2024-03-18"'),
        ('schemas = ["trades", "tbbo"]', 'schemas = ["mbo"]'),
        ('schemas = ["trades", "tbbo"]', 'schemas = ["trades", "trades"]'),
        ('stype_in = "continuous"', 'stype_in = "raw_symbol"'),
        (
            'out_dir = "~/cfds-data/databento/ticks"',
            'out_dir = "~/cfds-data/databento/ticks"\nx = 1',
        ),
    ],
)
def test_bad_config_is_rejected(old: str, new: str) -> None:
    assert old in TEXT
    with pytest.raises(ConfigError):
        load_config(TEXT.replace(old, new))


def test_out_dir_inside_repo_is_rejected(tmp_path: Path) -> None:
    text = TEXT.replace('"~/cfds-data/databento/ticks"', f'"{tmp_path / "data"}"')
    with pytest.raises(ConfigError, match="dentro del repo"):
        load_config(text, repo=tmp_path)


def test_check_cap() -> None:
    assert check_cap(Decimal("2"), Decimal("8"), Decimal("10")) == Decimal("10")
    with pytest.raises(BudgetError):
        check_cap(Decimal("2"), Decimal("8.01"), Decimal("10"))


def test_run_downloads_each_schema_with_exact_request_and_ledger(tmp_path: Path) -> None:
    c = cfg(tmp_path)
    f = Fake({"trades": 2.05, "tbbo": 3.42})
    added = run(f, c, NOW)
    assert [e["schema"] for e in added] == ["trades", "tbbo"]
    # El costo se pide para exactamente el mismo pedido que se baja.
    for cost, rng in zip(f.cost_calls, f.range_calls, strict=True):
        assert {k: v for k, v in rng.items() if k != "path"} == cost
        assert cost["start"] == "2024-03-18" and cost["end"] == "2024-03-23"
    ledger = read_ledger(tmp_path / LEDGER)
    assert [e["cost_usd"] for e in ledger] == ["2.05", "3.42"]
    assert ledger[0]["retrieved_at"] == "2026-12-01T12:00:00Z"
    assert (tmp_path / file_name(c, "trades")).exists()
    assert not list(tmp_path.glob("*.part"))


def test_rerun_does_not_pay_again(tmp_path: Path) -> None:
    c = cfg(tmp_path)
    run(Fake({"trades": 2.05, "tbbo": 3.42}), c, NOW)
    f = Fake({"trades": 2.05, "tbbo": 3.42})
    assert run(f, c, NOW) == []
    assert f.range_calls == [] and f.cost_calls == []
    assert estimate(f, c) == {}


def test_cap_is_cumulative_and_stops_before_download(tmp_path: Path) -> None:
    c = cfg(tmp_path)
    f = Fake({"trades": 6.0, "tbbo": 5.0})
    with pytest.raises(BudgetError):
        run(f, c, NOW)
    # El primero entra (6 ≤ 10); el segundo (6 + 5 > 10) se frena antes de bajar.
    assert [r["schema"] for r in f.range_calls] == ["trades"]
    assert len(read_ledger(tmp_path / LEDGER)) == 1


def test_cap_counts_previous_spend(tmp_path: Path) -> None:
    c = cfg(tmp_path)
    (tmp_path / LEDGER).write_text('{"file": "otro.dbn.zst", "cost_usd": "9.50"}\n')
    f = Fake({"trades": 1.0, "tbbo": 1.0})
    with pytest.raises(BudgetError):
        run(f, c, NOW)
    assert f.range_calls == []


def test_rejected_download_leaves_no_file_and_no_ledger_row(tmp_path: Path) -> None:
    c = cfg(tmp_path)
    f = Fake({"trades": 2.05, "tbbo": 3.42})

    def refuse(**kw: Any) -> None:
        Path(kw["path"]).write_bytes(b"half")
        raise RuntimeError("402 account_insufficient_funds")

    f.timeseries = SimpleNamespace(get_range=refuse)
    with pytest.raises(DatabentoError, match="account_insufficient_funds"):
        run(f, c, NOW)
    assert list(tmp_path.glob("*.dbn.zst*")) == []
    assert read_ledger(tmp_path / LEDGER) == []
