#!/usr/bin/env python3
"""Genera la máscara de tierra para las rutas estimadas por agua del globo AIS (#1077).

Lee la tierra de Natural Earth 1:10m (dominio público) del paquete `world-atlas@2.0.2` que ya usa la
UI (`ui/node_modules/world-atlas/land-10m.json`) y la pasa a una grilla equirectangular de
`CELLS_PER_DEG` celdas por grado. Es **conservadora**: una celda es tierra si cualquier parte de
ella toca tierra (se mira con `SUB` sub-filas por celda), así una ruta por celdas de agua no
corta la costa. Los canales (Suez, Panamá, Bósforo…) no están en la tierra de Natural Earth como
agua: los abre el gateway con `[[canal]]` de `config/sea_lanes.toml`.

Formato de `config/geo/land_mask.bin` (little endian):
    b"CFDLAND1", u16 ancho, u16 alto, u16 celdas por grado,
    y por fila (de norte a sur): u16 cantidad de tramos, y los largos de los tramos (u16),
    alternando agua y tierra, empezando por agua.

Uso (desde la raíz del repo, con `ui/node_modules` instalado):
    python3 tools/land_mask.py

Solo usa la biblioteca estándar de Python.
"""

from __future__ import annotations

import json
import struct
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "ui" / "node_modules" / "world-atlas" / "land-10m.json"
OUT = ROOT / "config" / "geo" / "land_mask.bin"
CELLS_PER_DEG = 20
SUB = 4


def rings(topo: dict) -> list[list[tuple[float, float]]]:
    sx, sy = topo["transform"]["scale"]
    tx, ty = topo["transform"]["translate"]
    arcs = []
    for arc in topo["arcs"]:
        x = y = 0
        pts = []
        for dx, dy in arc:
            x += dx
            y += dy
            pts.append((x * sx + tx, y * sy + ty))
        arcs.append(pts)
    out = []
    for g in topo["objects"]["land"]["geometries"]:
        polys = [g["arcs"]] if g["type"] == "Polygon" else g["arcs"]
        for poly in polys:
            for r in poly:
                pts: list[tuple[float, float]] = []
                for i in r:
                    a = arcs[i] if i >= 0 else arcs[~i][::-1]
                    pts.extend(a[1:] if pts else a)
                out.append(pts)
    return out


def main() -> None:
    topo = json.loads(SRC.read_text())
    w, h = 360 * CELLS_PER_DEG, 180 * CELLS_PER_DEG
    rows = h * SUB
    step = 180.0 / rows
    # Aristas por sub-fila que cruzan.
    buckets: dict[int, list[tuple[float, float, float, float]]] = defaultdict(list)
    for ring in rings(topo):
        for (x0, y0), (x1, y1) in zip(ring, ring[1:] + ring[:1]):
            if y0 == y1 or abs(x1 - x0) > 180:
                continue
            lo, hi = min(y0, y1), max(y0, y1)
            # sub-fila k tiene su centro en lat = 90 - (k + 0.5) * step
            k0 = max(0, int((90 - hi) / step - 0.5))
            k1 = min(rows - 1, int((90 - lo) / step - 0.5) + 1)
            for k in range(k0, k1 + 1):
                lat = 90 - (k + 0.5) * step
                if lo <= lat < hi:
                    buckets[k].append((x0, y0, x1, y1))
    land = [bytearray(w) for _ in range(h)]
    for k, edges in buckets.items():
        lat = 90 - (k + 0.5) * step
        xs = sorted(x0 + (lat - y0) * (x1 - x0) / (y1 - y0) for x0, y0, x1, y1 in edges)
        row = land[k // SUB]
        for a, b in zip(xs[0::2], xs[1::2]):
            c0 = max(0, int((a + 180) * CELLS_PER_DEG))
            c1 = min(w - 1, int((b + 180) * CELLS_PER_DEG))
            for c in range(c0, c1 + 1):
                row[c] = 1
    out = bytearray(b"CFDLAND1")
    out += struct.pack("<HHH", w, h, CELLS_PER_DEG)
    for row in land:
        runs = []
        cur, n = 0, 0
        for v in row:
            if v == cur:
                n += 1
            else:
                runs.append(n)
                cur, n = v, 1
        runs.append(n)
        out += struct.pack("<H", len(runs)) + struct.pack(f"<{len(runs)}H", *runs)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(bytes(out))
    print(f"{OUT.relative_to(ROOT)}: {w}×{h}, {len(out)} bytes")


if __name__ == "__main__":
    main()
