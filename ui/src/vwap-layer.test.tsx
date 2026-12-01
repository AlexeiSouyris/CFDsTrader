import { render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'

import { LiquidityChart } from '@/components/ui/liquidity-chart'
import { mergeVwap, TOOLS_KEY, vwapLayer } from '@/lib/analysis-layers'
import { chartBars, type ChartBar } from '@/lib/liquidity-bars'
import type { SessionVwap, VwapPoint } from '@/lib/liquidity-contracts'
import { LIQUIDITY_US100 as DATA } from '@/mocks'

const iso = (k: number) =>
  new Date(Date.UTC(2026, 10, 20, 14, 15 * k)).toISOString().replace('.000Z', 'Z')
const bar = (k: number): ChartBar => ({
  start: iso(k),
  end: iso(k + 1),
  open: '100',
  high: '101',
  low: '99',
  close: '100.5',
})

/** Un punto como lo manda el motor (valores de prueba: acá no se calcula nada). */
const pt = (v: string): VwapPoint => ({
  vwap: v,
  sd: '1',
  upper: ['101', '102', '103'],
  lower: ['99', '98', '97'],
})

const block = (
  points: (VwapPoint | null)[],
  status: SessionVwap['status'] = 'ok',
): SessionVwap => ({
  exchange: 'XNYS',
  anchor: 'session_open',
  price: 'hlc3',
  bands: ['1', '2', '3'],
  min_bars: 2,
  status,
  points: status === 'ok' ? points : [],
})

describe('vwapLayer (#1087)', () => {
  it('cada punto va al cierre de su vela y un null corta el tramo, en la línea y en cada banda', () => {
    const bars = [0, 1, 2, 3].map(bar)
    const l = vwapLayer(block([null, pt('100'), null, pt('100.4')]), bars)
    expect(l.vwap).toEqual([[{ at: iso(2), price: '100' }], [{ at: iso(4), price: '100.4' }]])
    expect(l.upper).toHaveLength(3)
    expect(l.lower[2]).toEqual([[{ at: iso(2), price: '97' }], [{ at: iso(4), price: '97' }]])
  })

  it('sin volumen no hay tramos y el estado lo dice', () => {
    const l = vwapLayer(block([], 'no_volume'), [bar(0)])
    expect(l.status).toBe('no_volume')
    expect(l.vwap).toEqual([])
  })

  it('las velas más viejas se suman antes, sin cortar el tramo que sigue', () => {
    const older = vwapLayer(block([pt('99'), pt('99.5')]), [bar(0), bar(1)])
    const newer = vwapLayer(block([pt('100'), pt('100.5')]), [bar(2), bar(3)])
    const m = mergeVwap(older, newer, iso(3))
    expect(m.vwap.flat().map((p) => p.price)).toEqual(['99', '99.5', '100', '100.5'])
  })
})

describe('capa VWAP en el gráfico (#1088)', () => {
  beforeEach(() => localStorage.clear())
  const bars = chartBars(DATA)
  const draw = (vwap: SessionVwap) =>
    render(
      <LiquidityChart
        instrument="US500"
        bars={bars}
        levels={[]}
        fvgs={[]}
        imbalance={[]}
        vwap={vwap}
      />,
    )

  it('apagada por defecto; prendida dibuja la línea y las bandas ±1/2/3 σ con su leyenda', () => {
    const points = bars.map((b, i) => (i < 2 ? null : pt(b.close)))
    const off = draw(block(points))
    expect(off.container.querySelector('[data-vwap]')).toBeNull()
    off.unmount()
    localStorage.setItem(TOOLS_KEY, JSON.stringify({ vwap: true }))
    const { container } = draw(block(points))
    expect(container.querySelectorAll('[data-vwap]').length).toBeGreaterThan(0)
    for (const k of ['1', '2', '3'])
      expect(container.querySelectorAll(`[data-vwap-band="${k}"]`).length).toBe(2)
    expect(screen.getByText(/VWAP de sesión · bandas ±1 \/ 2 \/ 3 σ/)).toBeInTheDocument()
  })

  it('sin volumen lo dice y no inventa la línea', () => {
    localStorage.setItem(TOOLS_KEY, JSON.stringify({ vwap: true }))
    const { container } = draw(block([], 'no_volume'))
    expect(container.querySelector('[data-vwap]')).toBeNull()
    expect(screen.getByText('sin volumen: VWAP no disponible')).toBeInTheDocument()
  })
})
