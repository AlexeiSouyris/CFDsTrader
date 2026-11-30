import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { EnergyRoutes } from '@/components/ui/energy-routes'
import { RouteGlobe } from '@/components/ui/route-globe'
import { angle, landDots, rotate, slerp, toVec } from '@/components/ui/route-globe-utils/globe'
import { isLand } from '@/components/ui/route-globe-utils/land'

const HUB = { name: 'Puerto A', lon: 50, lat: 26 }
const PLACES = [
  { name: 'Puerto B', lon: 121, lat: 30, note: 'nota B' },
  { name: 'Puerto C', lon: 4, lat: 52 },
]

afterEach(() => {
  vi.restoreAllMocks()
})

describe('geometría del globo', () => {
  it('toVec da vectores unitarios y slerp queda sobre la esfera entre los extremos', () => {
    const a = toVec(HUB.lon, HUB.lat)
    const b = toVec(121, 30)
    expect(Math.hypot(...a)).toBeCloseTo(1, 9)
    const m = slerp(a, b, 0.5)
    expect(Math.hypot(...m)).toBeCloseTo(1, 9)
    expect(angle(a, m)).toBeCloseTo(angle(a, b) / 2, 9)
    expect(slerp(a, b, 0)).toEqual(a)
  })

  it('girar por -lon pone el punto de frente (z máximo)', () => {
    const v = rotate(toVec(50, 0), (-50 * Math.PI) / 180, 0)
    expect(v[2]).toBeCloseTo(1, 9)
  })

  it('la máscara distingue tierra de mar en puntos obvios', () => {
    expect(isLand(20, 0)).toBe(true) // África central
    expect(isLand(-60, -10)).toBe(true) // Amazonía
    expect(isLand(100, 60)).toBe(true) // Siberia
    expect(isLand(-30, 0)).toBe(false) // Atlántico
    expect(isLand(-150, 0)).toBe(false) // Pacífico
    expect(isLand(51, 42)).toBe(false) // mar Caspio (agujero)
    expect(isLand(34, 43)).toBe(false) // mar Negro (agujero)
  })

  it('los puntos de tierra son una fracción razonable y se calculan una sola vez', () => {
    const dots = landDots(6000)
    expect(dots.length / 6000).toBeGreaterThan(0.2)
    expect(dots.length / 6000).toBeLessThan(0.4)
    expect(landDots(6000)).toBe(dots)
  })
})

describe('RouteGlobe', () => {
  it('monta sin canvas (jsdom) con nombre accesible y la lista de rutas', () => {
    render(<RouteGlobe hub={HUB} places={PLACES} label="Globo de prueba" />)
    expect(screen.getByRole('img', { name: /Globo de prueba/ })).toBeInTheDocument()
    const list = screen.getByRole('list', { name: 'Rutas desde Puerto A' })
    const items = within(list).getAllByRole('listitem')
    expect(items.map((li) => li.textContent)).toEqual([
      'Puerto A → Puerto B: nota B',
      'Puerto A → Puerto C',
    ])
  })

  it('respeta prefers-reduced-motion: no pide cuadros de animación', () => {
    const raf = vi.spyOn(window, 'requestAnimationFrame')
    vi.spyOn(window, 'matchMedia').mockImplementation(
      (q: string) =>
        ({
          matches: q.includes('reduce'),
          media: q,
          addEventListener: vi.fn(),
          removeEventListener: vi.fn(),
        }) as unknown as MediaQueryList,
    )
    const ctx = fakeCtx()
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as never)
    const { container } = render(<RouteGlobe hub={HUB} places={PLACES} label="Globo" />)
    expect(container.querySelector('[data-route-globe]')).toHaveAttribute('data-motion', 'reduced')
    expect(raf).not.toHaveBeenCalled()
  })

  it('con movimiento completo anima con requestAnimationFrame', () => {
    const raf = vi.spyOn(window, 'requestAnimationFrame').mockReturnValue(1)
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(fakeCtx() as never)
    const { container } = render(
      <RouteGlobe hub={HUB} places={PLACES} label="Globo" motion="full" />,
    )
    expect(container.querySelector('[data-route-globe]')).toHaveAttribute('data-motion', 'full')
    expect(raf).toHaveBeenCalled()
  })

  it('las flechas del teclado redibujan el globo', () => {
    const ctx = fakeCtx()
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as never)
    render(<RouteGlobe hub={HUB} places={PLACES} label="Globo" motion="reduced" />)
    const before = ctx.clearRect.mock.calls.length
    fireEvent.keyDown(screen.getByRole('img'), { key: 'ArrowLeft' })
    expect(ctx.clearRect.mock.calls.length).toBeGreaterThan(before)
  })
})

describe('EnergyRoutes', () => {
  it('marca todo como ejemplo y cambia de puerto de carga', () => {
    render(<EnergyRoutes motion="reduced" />)
    expect(screen.getByRole('note')).toHaveTextContent(/Ejemplo, no son datos reales/)
    expect(screen.getByRole('img', { name: /no son datos reales/ })).toBeInTheDocument()
    expect(screen.getByRole('list', { name: /Ras Tanura/ })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: /Sabine Pass/ }))
    expect(screen.getByRole('button', { name: /Sabine Pass/ })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    expect(screen.getByRole('list', { name: /Sabine Pass/ })).toBeInTheDocument()
  })

  it('marca los pasos estrechos en el globo y la tabla, sin cifras inventadas', () => {
    render(<EnergyRoutes motion="reduced" />)
    const hot = screen.getByRole('list', { name: 'Puntos calientes marcados' })
    expect(within(hot).getAllByRole('listitem')).toHaveLength(8)
    expect(hot).toHaveTextContent(/Estrecho de Ormuz/)
    const table = screen.getByRole('table', { name: /Pasos estrechos/ })
    const ormuz = within(table).getByRole('row', { name: /Estrecho de Ormuz/ })
    expect(
      within(ormuz)
        .getAllByRole('cell')
        .map((c) => c.textContent),
    ).toEqual(['sin datos', 'sin datos'])
    expect(table.querySelector('tbody')?.textContent).not.toMatch(/\d/)
  })
})

function fakeCtx() {
  return {
    clearRect: vi.fn(),
    beginPath: vi.fn(),
    arc: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    closePath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    fillRect: vi.fn(),
    setTransform: vi.fn(),
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
  }
}
