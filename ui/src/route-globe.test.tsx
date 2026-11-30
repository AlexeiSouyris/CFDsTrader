import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { EnergyRoutes } from '@/components/ui/energy-routes'
import { RouteGlobe } from '@/components/ui/route-globe'
import { angle, landDots, rotate, slerp, toVec } from '@/components/ui/route-globe-utils/globe'
import { isLand } from '@/components/ui/route-globe-utils/land'
import type { GatewayChokepoints, GatewayVessels } from '@/lib/chokepoints-contracts'
import { clearRemoteCache } from '@/lib/liquidity-api'

const HUB = { name: 'Puerto A', lon: 50, lat: 26 }
const PLACES = [
  { name: 'Puerto B', lon: 121, lat: 30, note: 'nota B' },
  { name: 'Puerto C', lon: 4, lat: 52 },
]

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  clearRemoteCache()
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

/** Respuesta inventada con la forma de `gateway_chokepoints.v1` (no son datos reales). */
const CHOKE: GatewayChokepoints = {
  as_of: '2026-11-30T18:00:00Z',
  sources: {
    transits:
      'International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates',
    conflict: 'The GDELT Project',
  },
  chokepoints: [
    {
      chokepoint_id: 'chokepoint6',
      name: 'Estrecho de Ormuz',
      lon: 56.4,
      lat: 26.6,
      days: [
        {
          date: '2026-11-19',
          n_tanker: 38,
          n_total: 99,
          capacity_tanker: 3000000,
          available_at: '2026-11-25T15:00:00Z',
        },
        {
          date: '2026-11-20',
          n_tanker: 1041,
          n_total: 1102,
          capacity_tanker: 3210000,
          available_at: '2026-11-25T15:00:00Z',
        },
      ],
      conflict: { computed_at: '2026-11-30T17:56:00Z', window_days: 7, n_events: 12 },
    },
    {
      chokepoint_id: 'chokepoint4',
      name: 'Bab el-Mandeb',
      lon: 43.4,
      lat: 12.6,
      days: [],
      conflict: null,
    },
  ],
}

const answer = (status: number, body: unknown) =>
  vi.fn(async () =>
    status === 200 ? new Response(JSON.stringify(body), { status }) : new Response('x', { status }),
  ) as unknown as typeof fetch

describe('EnergyRoutes', () => {
  it('marca las rutas como ejemplo y cambia de puerto de carga', () => {
    vi.stubGlobal('fetch', answer(503, null))
    render(<EnergyRoutes motion="reduced" />)
    expect(screen.getByRole('note')).toHaveTextContent(/rutas son de ejemplo/)
    expect(screen.getByRole('img', { name: /no son viajes reales/ })).toBeInTheDocument()
    expect(screen.getByRole('list', { name: /Ras Tanura/ })).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: /Sabine Pass/ }))
    expect(screen.getByRole('button', { name: /Sabine Pass/ })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    expect(screen.getByRole('list', { name: /Sabine Pass/ })).toBeInTheDocument()
  })

  it('sin gateway: los pasos en su lugar, sin cifras inventadas', async () => {
    vi.stubGlobal('fetch', answer(503, null))
    render(<EnergyRoutes motion="reduced" />)
    expect(await screen.findByText(/Sin conexión con el gateway/)).toBeInTheDocument()
    const hot = screen.getByRole('list', { name: 'Puntos calientes marcados' })
    expect(within(hot).getAllByRole('listitem')).toHaveLength(8)
    const table = screen.getByRole('table', { name: /Pasos estrechos/ })
    const ormuz = within(table).getByRole('row', { name: /Estrecho de Ormuz/ })
    expect(
      within(ormuz)
        .getAllByRole('cell')
        .map((c) => c.textContent),
    ).toEqual(['sin datos', 'sin datos'])
    expect(table.querySelector('tbody')?.textContent).not.toMatch(/\d/)
  })

  it('con datos del motor: muestra el último día y el conteo tal cual, con sus fuentes', async () => {
    const fetch = answer(200, CHOKE)
    vi.stubGlobal('fetch', fetch)
    render(<EnergyRoutes motion="reduced" />)
    await screen.findByText(/Fuentes: International Monetary Fund, PortWatch/)
    const table = screen.getByRole('table', { name: /Pasos estrechos/ })
    const ormuz = within(table).getByRole('row', { name: /Estrecho de Ormuz/ })
    expect(fetch).toHaveBeenCalledWith('/api/v1/chokepoints', expect.anything())
    const [tankers, conflict] = within(ormuz).getAllByRole('cell')
    expect(tankers).toHaveTextContent(/^1\.041/)
    expect(tankers).toHaveTextContent(/20 nov/)
    expect(conflict).toHaveTextContent(/^12/)
    expect(conflict).toHaveTextContent(/7 días/)
    const bab = within(table).getByRole('row', { name: /Bab el-Mandeb/ })
    expect(
      within(bab)
        .getAllByRole('cell')
        .map((c) => c.textContent),
    ).toEqual(['sin datos', 'sin datos'])
    const hot = screen.getByRole('list', { name: 'Puntos calientes marcados' })
    expect(within(hot).getAllByRole('listitem')).toHaveLength(2)
    expect(hot).toHaveTextContent(/1\.041 buques tanque/)
    expect(screen.getByText(/Fuentes: International Monetary Fund, PortWatch/)).toBeInTheDocument()
    expect(screen.queryByText(/Sin conexión/)).toBeNull()
  })

  it('dibuja los buques tanque del motor y los cuenta, sin inventar', async () => {
    const VESSELS: GatewayVessels = {
      as_of: '2026-11-30T20:00:00Z',
      window_minutes: 60,
      source: 'AISStream.io',
      vessels: [
        {
          mmsi: '538000001',
          name: 'TEST TANKER',
          ship_type: 80,
          chokepoint_id: 'chokepoint6',
          lat: 26.5,
          lon: 56.5,
          sog: 11.5,
          cog: 290,
          destination: 'FUJAIRAH',
          available_at: '2026-11-30T19:55:00Z',
        },
        {
          mmsi: '538000002',
          name: null,
          ship_type: 84,
          chokepoint_id: 'chokepoint4',
          lat: 12.6,
          lon: 43.4,
          sog: null,
          cog: null,
          destination: null,
          available_at: '2026-11-30T19:40:00Z',
        },
      ],
    }
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async (url: string) =>
          new Response(JSON.stringify(url === '/api/v1/vessels' ? VESSELS : CHOKE), {
            status: 200,
          }),
      ) as unknown as typeof fetch,
    )
    render(<EnergyRoutes motion="reduced" />)
    expect(await screen.findByText('2 buques tanque marcados en el globo.')).toBeInTheDocument()
    expect(screen.getByText(/2 buques tanque vistos en los últimos 60 minutos/)).toBeInTheDocument()
    expect(screen.getByText(/AISStream\.io\./)).toBeInTheDocument()
  })

  it('sin la ruta de buques lo dice y no dibuja ninguno', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) =>
        url === '/api/v1/vessels'
          ? new Response('x', { status: 503 })
          : new Response(JSON.stringify(CHOKE), { status: 200 }),
      ) as unknown as typeof fetch,
    )
    render(<EnergyRoutes motion="reduced" />)
    expect(await screen.findByText(/Buques: sin conexión con el gateway/)).toBeInTheDocument()
    expect(screen.queryByText(/marcados en el globo/)).toBeNull()
  })

  it('una respuesta que no es el contrato cuenta como sin conexión', async () => {
    vi.stubGlobal('fetch', answer(200, { as_of: 'x', series: [] }))
    render(<EnergyRoutes motion="reduced" />)
    await waitFor(() => expect(screen.getByText(/Sin conexión con el gateway/)).toBeInTheDocument())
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
