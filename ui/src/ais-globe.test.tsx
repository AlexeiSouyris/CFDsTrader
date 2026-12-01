import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { decodeArcs, ring } from '@/components/ui/ais-globe/land-mask'
import {
  CATEGORY_STYLE,
  GATE_MODEL,
  PORT_MODEL,
  STATE_STYLE,
  mix,
  shade,
  shipModel,
  vesselHeading,
} from '@/components/ui/ais-globe/models'
import { drawLand, projectV, unproject, unrotate } from '@/components/ui/ais-globe/render'
import { EnergyRoutes } from '@/components/ui/energy-routes'
import { rotate, toVec } from '@/components/ui/route-globe-utils/globe'
import {
  CATEGORIES,
  type AisVessel,
  type GatewayAisStatus,
  type GatewayAisTrack,
  type GatewayAisVessels,
} from '@/lib/ais-contracts'
import type { GatewayChokepoints } from '@/lib/chokepoints-contracts'
import { clearRemoteCache } from '@/lib/liquidity-api'

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  clearRemoteCache()
})
beforeEach(() => {
  try {
    localStorage.clear()
  } catch {
    // sin almacenamiento
  }
})

describe('geometría y modelos del globo AIS', () => {
  it('unrotate deshace rotate y unproject es la inversa de la proyección', () => {
    const v = toVec(56.4, 26.6)
    const r = rotate(v, 0.7, -0.3)
    const back = unrotate(r, 0.7, -0.3)
    back.forEach((x, i) => expect(x).toBeCloseTo(v[i], 9))
    const view = { cx: 200, cy: 200, r: 150, yaw: -0.9, tilt: 0.4 }
    const p = projectV(v, view)
    expect(p.z).toBeGreaterThan(0)
    const ll = unproject(p.x, p.y, view)!
    expect(ll.lon).toBeCloseTo(56.4, 6)
    expect(ll.lat).toBeCloseTo(26.6, 6)
    expect(unproject(0, 0, view)).toBeNull()
  })

  it('cada categoría tiene modelo, color y nombre; las normales son unitarias', () => {
    for (const c of CATEGORIES) {
      const m = shipModel(c)
      expect(m.faces.length).toBeGreaterThan(6)
      expect(CATEGORY_STYLE[c].color).toMatch(/^#[0-9a-f]{6}$/)
      for (const f of m.faces) {
        expect(Math.hypot(...f.n)).toBeCloseTo(1, 6)
        for (const i of f.idx) expect(m.verts[i]).toBeDefined()
      }
      // Eslora 1: de -0.5 a 0.5 en x.
      const xs = m.verts.map((v) => v[0])
      expect(Math.min(...xs)).toBeCloseTo(-0.5, 2)
      expect(Math.max(...xs)).toBeCloseTo(0.5, 2)
    }
    expect(shipModel(null).faces.length).toBeGreaterThan(0)
    expect(PORT_MODEL.faces.length).toBeGreaterThan(0)
    expect(GATE_MODEL.faces.length).toBeGreaterThan(0)
    expect(CATEGORY_STYLE.tanker_crude.color).toBe('#ff2a2a')
    expect(shipModel('gas_lng')).not.toBe(shipModel('tanker_crude'))
  })

  it('las caras de un casco apuntan hacia afuera (la cubierta hacia arriba)', () => {
    const deck = shipModel('tanker').faces.find((f) => f.tone === 'deck')!
    expect(deck.n[2]).toBeGreaterThan(0.99)
  })

  it('colores: mezcla y sombra', () => {
    expect(mix('#000000', '#ffffff', 0.5)).toBe('#808080')
    expect(shade('#808080', 2)).toBe('#ffffff')
    expect(STATE_STYLE.casi_cerrado.label).toBe('casi cerrado')
  })

  it('rumbo: proa, si no rumbo sobre el fondo, si no nada', () => {
    expect(vesselHeading(vessel({ heading: 10, cog: 20 }))).toBe(10)
    expect(vesselHeading(vessel({ heading: null, cog: 20 }))).toBe(20)
    expect(vesselHeading(vessel({ heading: null, cog: null }))).toBeNull()
  })

  it('decodifica arcos de TopoJSON cuantizados y arma anillos con arcos al revés', () => {
    const arcs = decodeArcs({
      transform: { scale: [1, 1], translate: [10, 20] },
      arcs: [
        [
          [0, 0],
          [1, 0],
          [0, 1],
        ],
        [
          [1, 1],
          [-1, 0],
        ],
      ],
      objects: {},
    })
    expect(arcs[0]).toEqual([
      [10, 20],
      [11, 20],
      [11, 21],
    ])
    expect(ring(arcs, [0, 1])).toEqual([
      [10, 20],
      [11, 20],
      [11, 21],
      [10, 21],
    ])
    expect(ring(arcs, [~1])).toEqual([
      [10, 21],
      [11, 21],
    ])
  })

  it('la tierra se pinta en celdas nítidas en píxeles del dispositivo, nada fuera del disco', () => {
    const img = { data: new Uint8ClampedArray(40 * 40 * 4), width: 40, height: 40 }
    const all = { sample: () => 1, hd: true }
    drawLand(img, { cx: 10, cy: 10, r: 8, yaw: 0, tilt: 0 }, 2, all, 2)
    const px = (x: number, y: number) => img.data[(y * 40 + x) * 4 + 3]
    expect(px(20, 20)).toBe(255) // centro del disco
    expect(px(0, 0)).toBe(0) // esquina, fuera del disco
  })
})

function vessel(over: Partial<AisVessel> = {}): AisVessel {
  return {
    mmsi: '538000001',
    imo: 9300001,
    name: 'TEST VLCC',
    ship_type: 80,
    category: 'tanker_crude',
    confidence: 'baja',
    category_basis: 'tipo AIS 80 + eslora 333 m (≥ 230 m)',
    length_m: 333,
    beam_m: 60,
    draught: 20.5,
    destination: 'NL RTM',
    eta: '2026-12-20T06:00:00Z',
    zone_id: 'chokepoint6',
    chokepoint_id: 'chokepoint6',
    lat: 26.5,
    lon: 56.5,
    sog: 12,
    cog: 290,
    heading: 291,
    nav_status: 0,
    available_at: new Date(Date.now() - 5 * 60_000).toISOString().replace(/\.\d+Z$/, 'Z'),
    static_at: '2026-12-01T10:00:00Z',
    ...over,
  }
}

/** Respuestas inventadas con la forma de los contratos (no son datos reales). */
const VESSELS = (): GatewayAisVessels => ({
  as_of: '2026-12-01T12:00:00Z',
  window_minutes: 120,
  source: 'AISStream.io',
  vessels: [
    vessel(),
    vessel({
      mmsi: '219000001',
      name: 'BOX ONE',
      category: 'container',
      ship_type: 71,
      heading: null,
      cog: null,
    }),
    vessel({ mmsi: '219000002', name: null, category: null, confidence: null, ship_type: 70 }),
  ],
})

const STATUS = (over: Partial<GatewayAisStatus['feed']> = {}): GatewayAisStatus => ({
  as_of: '2026-12-01T12:00:00Z',
  source: 'AISStream.io',
  feed: {
    last_message_at: new Date(Date.now() - 60_000).toISOString(),
    down_since: null,
    last_computed_at: new Date(Date.now() - 120_000).toISOString(),
    service_running: true,
    ...over,
  },
  chokepoints: [
    {
      chokepoint_id: 'chokepoint6',
      name: 'Estrecho de Ormuz',
      lat: 26.6,
      lon: 56.4,
      status: {
        computed_at: '2026-12-01T11:58:00Z',
        window_hours: 6,
        n_recent: 3,
        baseline_windows: 10,
        baseline_median: 20,
        baseline_min: 12,
        baseline_max: 28,
        share_as_low: 0,
        ratio: 0.15,
        coverage: 1,
        state: 'casi_cerrado',
        reason: null,
      },
    },
    { chokepoint_id: 'chokepoint4', name: 'Bab el-Mandeb', lat: 12.6, lon: 43.4, status: null },
  ],
  ports: [
    {
      id: 'fujairah',
      name: 'Fujairah',
      locode: 'AEFJR',
      lat: 25.18806,
      lon: 56.35972,
      kinds: ['crude', 'product'],
      approx: false,
      source: 'https://en.wikipedia.org/wiki/Port_of_Fujairah',
    },
  ],
})

const TRACK: GatewayAisTrack = {
  as_of: '2026-12-01T12:00:00Z',
  mmsi: '538000001',
  track_hours: 72,
  source: 'AISStream.io',
  past: [
    { lat: 26.7, lon: 50.1, sog: 0.1, available_at: '2026-11-30T06:00:00Z' },
    { lat: 26.5, lon: 56.5, sog: 12, available_at: '2026-12-01T11:55:00Z' },
  ],
  origin: {
    port: { id: 'ras_tanura', name: 'Ras Tanura', lat: 26.7, lon: 50.05 },
    seen_at: '2026-11-30T06:00:00Z',
    basis: 'inferido: último punto guardado quieto dentro del radio del puerto',
  },
  destination: {
    declared: 'NL RTM',
    eta: '2026-12-20T06:00:00Z',
    port: { id: 'rotterdam', name: 'Róterdam', lat: 51.885, lon: 4.2867 },
    matched_by: 'locode',
  },
  predicted: {
    basis: 'estimada: carriles de config/sea_lanes.toml hasta el destino declarado',
    points: [
      [26.5, 56.5],
      [30.4, 32.35],
      [51.885, 4.2867],
    ],
    distance_nm: 6300.4,
    hours_at_current_sog: 525,
  },
}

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

function gateway(over: Record<string, () => Response> = {}) {
  const fn = vi.fn(async (url: string) => {
    const path = url.split('?')[0]
    if (over[path]) return over[path]()
    const body =
      path === '/api/v1/ais/vessels'
        ? VESSELS()
        : path === '/api/v1/ais/status'
          ? STATUS()
          : path === '/api/v1/ais/track'
            ? TRACK
            : path === '/api/v1/chokepoints'
              ? CHOKE
              : null
    return body
      ? new Response(JSON.stringify(body), { status: 200 })
      : new Response('x', { status: 404 })
  })
  vi.stubGlobal('fetch', fn as unknown as typeof fetch)
  return fn
}

describe('EnergyRoutes con el globo AIS', () => {
  it('sin gateway: los pasos en su lugar, sin cifras ni buques inventados', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('x', { status: 503 })) as unknown as typeof fetch,
    )
    render(<EnergyRoutes motion="reduced" />)
    expect(await screen.findByText(/Sin conexión con el gateway: el estado/)).toBeInTheDocument()
    const table = screen.getByRole('table', { name: /Pasos estrechos/ })
    expect(within(table).getAllByRole('row')).toHaveLength(9)
    const ormuz = within(table).getByRole('row', { name: /Estrecho de Ormuz/ })
    expect(
      within(ormuz)
        .getAllByRole('cell')
        .map((c) => c.textContent),
    ).toEqual(['sin datos', 'sin datos', 'sin datos'])
    expect(screen.getByText(/Sin buques: no hay conexión/)).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /Globo con los buques AIS/ })).toBeInTheDocument()
  })

  it('con datos: estado del paso con su incertidumbre, conteo por categoría y fuentes', async () => {
    gateway()
    render(<EnergyRoutes motion="reduced" />)
    const alert = await screen.findByText(/Estrecho de Ormuz: tránsito casi cerrado según AIS/)
    expect(alert).toHaveTextContent(/3 buques en movimiento en 6 h frente a una mediana de 20/)
    expect(alert).toHaveTextContent(/no una confirmación/)
    expect(alert.textContent).not.toMatch(/compr|vend|ganan/i)
    expect(
      await screen.findByText('3 buques marcados en el globo de 3 recibidos.'),
    ).toBeInTheDocument()
    const legend = screen.getByRole('list', { name: 'Filtrar buques por categoría' })
    expect(
      within(legend).getByRole('button', { name: /Petrolero de crudo: 1 buque/ }),
    ).toHaveAttribute('aria-pressed', 'true')
    const table = screen.getByRole('table', { name: /Pasos estrechos/ })
    const ormuz = within(table).getByRole('row', { name: /Estrecho de Ormuz/ })
    expect(within(ormuz).getAllByRole('cell')[0]).toHaveTextContent('casi cerrado')
    expect(screen.getByText(/Fuentes: International Monetary Fund, PortWatch/)).toHaveTextContent(
      /AISStream\.io/,
    )
  })

  it('filtrar una categoría la saca del globo y queda guardado', async () => {
    gateway()
    render(<EnergyRoutes motion="reduced" />)
    await screen.findByText('3 buques marcados en el globo de 3 recibidos.')
    fireEvent.click(screen.getByRole('button', { name: /Petrolero de crudo: 1 buque/ }))
    expect(screen.getByText('2 buques marcados en el globo de 3 recibidos.')).toBeInTheDocument()
    expect(JSON.parse(localStorage.getItem('cfds.energy.ais.filters')!)).not.toContain(
      'tanker_crude',
    )
    fireEvent.click(screen.getByRole('button', { name: 'ninguna' }))
    expect(screen.getByText('0 buques marcados en el globo de 3 recibidos.')).toBeInTheDocument()
  })

  it('elegir un buque muestra la ficha: origen inferido, destino declarado y ruta estimada', async () => {
    const fetch = gateway()
    render(<EnergyRoutes motion="reduced" />)
    await screen.findByText('3 buques marcados en el globo de 3 recibidos.')
    fireEvent.change(screen.getByRole('combobox', { name: 'Elegir buque' }), {
      target: { value: '538000001' },
    })
    const card = await screen.findByRole('region', { name: 'Ficha de TEST VLCC' })
    await within(card).findByText('Ras Tanura')
    expect(fetch).toHaveBeenCalledWith('/api/v1/ais/track?mmsi=538000001', expect.anything())
    expect(card).toHaveTextContent(/inferido/)
    expect(card).toHaveTextContent(/«NL RTM»/)
    expect(card).toHaveTextContent(/reconocido como Róterdam/)
    expect(card).toHaveTextContent(/estimada/)
    expect(card).toHaveTextContent(/Petrolero de crudo/)
    expect(card).toHaveTextContent(/confianza baja/)
    expect(card).toHaveTextContent(/333 × 60 m/)
    expect(card).toHaveTextContent(/AIS no manda el año/)
    fireEvent.click(within(card).getByRole('button', { name: 'Cerrar' }))
    expect(screen.queryByRole('region', { name: /Ficha de/ })).toBeNull()
  })

  it('fuente caída: lo dice con la hora, en vez de mostrar datos como si fueran frescos', async () => {
    const down = '2026-12-01T09:30:00Z'
    gateway({
      '/api/v1/ais/status': () =>
        new Response(JSON.stringify(STATUS({ down_since: down })), { status: 200 }),
    })
    render(<EnergyRoutes motion="reduced" />)
    expect(
      await screen.findByText(/Fuente AIS caída desde el 01 dic, 09:30 UTC/),
    ).toBeInTheDocument()
  })

  it('servicio detenido: lo dice', async () => {
    gateway({
      '/api/v1/ais/status': () =>
        new Response(
          JSON.stringify(
            STATUS({ service_running: false, last_computed_at: '2026-12-01T08:00:00Z' }),
          ),
          { status: 200 },
        ),
    })
    render(<EnergyRoutes motion="reduced" />)
    expect(
      await screen.findByText(/Servicio AIS detenido: último cálculo el 01 dic, 08:00 UTC/),
    ).toBeInTheDocument()
  })

  it('los avisos del navegador se piden solo al tocar el botón', async () => {
    gateway()
    const request = vi.fn(async () => 'granted' as NotificationPermission)
    class FakeNotification {
      static permission: NotificationPermission = 'default'
      static requestPermission = request
    }
    vi.stubGlobal('Notification', FakeNotification)
    render(<EnergyRoutes motion="reduced" />)
    await screen.findByText('3 buques marcados en el globo de 3 recibidos.')
    expect(request).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('button', { name: /Avisarme si cambia un paso/ }))
    await waitFor(() => expect(request).toHaveBeenCalledTimes(1))
    await waitFor(() =>
      expect(screen.getByRole('button', { name: /Avisarme si cambia un paso/ })).toHaveAttribute(
        'aria-pressed',
        'true',
      ),
    )
  })

  it('una respuesta que no es el contrato cuenta como sin conexión', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () => new Response(JSON.stringify({ as_of: 'x' }), { status: 200 }),
      ) as unknown as typeof fetch,
    )
    render(<EnergyRoutes motion="reduced" />)
    await waitFor(() =>
      expect(screen.getByText(/Sin conexión con el gateway: el estado/)).toBeInTheDocument(),
    )
  })
})
