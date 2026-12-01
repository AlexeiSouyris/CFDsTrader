/**
 * Escalas del gráfico del barrido (#1028): marcas "redondas" del eje de capital, inicios de mes del
 * eje de tiempo y la opacidad de cada curva según el puesto del motor. Solo presentación.
 */
/** Valores "redondos" para la escala (1, 2, 2,5, 5 × 10ⁿ). */
export function niceTicks(lo: number, hi: number, count = 5): number[] {
  if (!(hi > lo)) return [lo]
  const raw = (hi - lo) / count
  const mag = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw
  const out: number[] = []
  for (let v = Math.ceil(lo / step) * step; v <= hi + step * 1e-9; v += step) out.push(v)
  return out
}

/** Inicio de mes cada `every` meses dentro de [t0, t1] (ms UTC). */
export function monthTicks(t0: number, t1: number, maxTicks = 7): number[] {
  const months = (t1 - t0) / (30.4 * 86_400_000)
  const every = [1, 2, 3, 6, 12, 24].find((m) => months / m <= maxTicks) ?? 24
  const d = new Date(t0)
  let y = d.getUTCFullYear()
  let m = Math.ceil((d.getUTCMonth() + (d.getUTCDate() > 1 ? 1 : 0)) / every) * every
  const out: number[] = []
  for (;;) {
    y += Math.floor(m / 12)
    m %= 12
    const t = Date.UTC(y, m, 1)
    if (t > t1) break
    out.push(t)
    m += every
  }
  return out
}

export const MONTH = new Intl.DateTimeFormat('es-AR', {
  month: 'short',
  year: '2-digit',
  timeZone: 'UTC',
})
export const MONEY = new Intl.NumberFormat('es-AR', { maximumFractionDigits: 0 })

/** Opacidad por puesto: la mejor casi opaca, la peor tenue; mientras corre, todas iguales. */
export const rankAlpha = (rank: number | undefined, n: number) =>
  rank === undefined || n <= 1 ? 0.5 : 0.9 - (0.75 * (rank - 1)) / (n - 1)
