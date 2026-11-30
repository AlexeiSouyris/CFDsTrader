"""Genera el fixture SINTÉTICO de `engine/crates/indicators/tests/tv_compare.rs` (#945).

Imita el CSV de «Exportar datos del gráfico» de TradingView: `time` (UNIX), OHLC, `Volume` y una
columna por `plot` (`sma5`, `ema8`, `atr6`, `rsi14`). Las velas son inventadas (generador
determinista, sin precios de ningún proveedor) y los indicadores salen de las fórmulas publicadas
de Pine (`ta.sma`, `ta.ema`, `ta.atr`) en aritmética decimal exacta, redondeadas a 8 decimales
como una exportación en coma flotante. `rsi14` queda vacía: el motor no tiene RSI y se ignora.

    python3 tools/verify/make_tv_export_fixture.py > engine/crates/indicators/tests/fixtures/tv_export_synthetic.csv
"""

from decimal import Decimal, getcontext

getcontext().prec = 50

N = 60
T0 = 1793714400  # 2026-11-03T14:00:00Z
STEP = 3600

Bar = tuple[int, Decimal, Decimal, Decimal, Decimal]


def candles() -> list[Bar]:
    seed = 945
    price = Decimal("5000")
    out = []
    for i in range(N):
        seed = (seed * 1103515245 + 12345) % 2**31
        move = Decimal(seed % 2001 - 1000) / Decimal(100)  # −10 a +10 puntos
        o = price
        c = o + move
        seed = (seed * 1103515245 + 12345) % 2**31
        h = max(o, c) + Decimal(seed % 500) / Decimal(100)
        seed = (seed * 1103515245 + 12345) % 2**31
        lo = min(o, c) - Decimal(seed % 500) / Decimal(100)
        out.append((T0 + i * STEP, o, h, lo, c))
        price = c
    return out


def sma(xs: list[Decimal], n: int) -> list[Decimal | None]:
    return [
        sum(xs[i + 1 - n : i + 1]) / n if i + 1 >= n else None for i in range(len(xs))
    ]


def ema(xs: list[Decimal], n: int) -> list[Decimal | None]:
    alpha = Decimal(2) / (n + 1)
    seed = sma(xs, n)
    out: list[Decimal | None] = []
    prev: Decimal | None = None
    for i, x in enumerate(xs):
        prev = seed[i] if prev is None else prev + alpha * (x - prev)
        out.append(prev)
    return out


def atr(bars: list[Bar], n: int) -> list[Decimal | None]:
    tr = []
    for i, (_, _, h, lo, _) in enumerate(bars):
        if i == 0:
            tr.append(h - lo)
        else:
            pc = bars[i - 1][4]
            tr.append(max(h - lo, abs(h - pc), abs(lo - pc)))
    out: list[Decimal | None] = []
    prev: Decimal | None = None
    for i, v in enumerate(tr):
        if prev is not None:
            prev = (prev * (n - 1) + v) / n
        elif i + 1 == n:
            prev = sum(tr[:n]) / n
        out.append(prev)
    return out


def fmt(v: Decimal | None) -> str:
    return "" if v is None else str(v.quantize(Decimal("0.00000001")))


def main() -> None:
    bars = candles()
    closes = [b[4] for b in bars]
    cols = [sma(closes, 5), ema(closes, 8), atr(bars, 6)]
    print(
        "# SINTÉTICO: velas inventadas, no son de TradingView ni de ningún broker (#945)."
    )
    print(
        "# Generado por tools/verify/make_tv_export_fixture.py con las fórmulas de Pine."
    )
    print("time,open,high,low,close,Volume,sma5,ema8,atr6,rsi14")
    for i, (t, o, h, lo, c) in enumerate(bars):
        vals = ",".join(fmt(col[i]) for col in cols)
        print(f"{t},{o},{h},{lo},{c},100,{vals},")


if __name__ == "__main__":
    main()
