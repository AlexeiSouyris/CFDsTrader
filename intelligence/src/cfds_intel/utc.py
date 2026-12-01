"""Formato de timestamps de los contratos: RFC 3339 en UTC, en segundos, con `Z`."""

from datetime import UTC, datetime


def utc_z(t: datetime) -> str:
    return t.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
