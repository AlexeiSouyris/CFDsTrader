import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { decodeArcs, ring, splitOnLand } from '@/components/ui/ais-globe/land-mask'
import {
  drawLand,
  projectV,
  screenHeading,
  unproject,
  unrotate,
} from '@/components/ui/ais-globe/render'
import {
  CATEGORY_STYLE,
  HULL,
  STATE_STYLE,
  hullPoints,
  mix,
  shade,
  vesselHeading,
} from '@/components/ui/ais-globe/styles'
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
import { act } from 'react'
import { clearFocusedChokepoint, focusChokepoint } from '@/lib/terminal-focus'
import { AisGlobe } from '@/components/ui/ais-globe/ais-globe'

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

describe('geometría, estilos y superficie del globo AIS', () => {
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

  it('cada categoría tiene color apagado y nombre; el crudo sigue en rojo', () => {
    for (const c of CATEGORIES) {
      expect(CATEGORY_STYLE[c].color).toMatch(/^#[0-9a-f]{6}$/)
      expect(CATEGORY_STYLE[c].label.length).toBeGreaterThan(2)
    }
    expect(CATEGORY_STYLE.tanker_crude.color).toBe('#e03131')
    // Casco: eslora 1 de -0.5 a 0.5, proa en +x.
    const xs = HULL.map((p) => p[0])
    expect(Math.min(...xs)).toBe(-0.5)
    expect(Math.max(...xs)).toBe(0.5)
    expect(hullPoints(14).split(' ')).toHaveLength(HULL.length)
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

  it('el rumbo en pantalla: norte hacia arriba y este a la derecha en el centro', () => {
    const view = {
      cx: 200,
      cy: 200,
      r: 150,
      yaw: -56.4 * (Math.PI / 180),
      tilt: 26.6 * (Math.PI / 180),
    }
    const n = screenHeading(56.4, 26.6, 0, view)
    expect(n.x).toBeCloseTo(200, 6)
    expect(n.y).toBeCloseTo(200, 6)
    expect(n.dy).toBeCloseTo(-1, 3)
    expect(screenHeading(56.4, 26.6, 90, view).dx).toBeCloseTo(1, 3)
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

  it('la superficie: nada fuera del disco, y el buque en agua cae sobre píxeles de agua', () => {
    // Tierra al este de 57° (como la costa de Irán en el estrecho de Ormuz), agua al oeste.
    const east = (lon: number) => (lon > 57 ? 1 : 0)
    const mask = { sample: east, shelf: east, hd: true, bbox: null }
    const view = { cx: 50, cy: 50, r: 2000, yaw: -57 * (Math.PI / 180), tilt: 26 * (Math.PI / 180) }
    const img = { data: new Uint8ClampedArray(100 * 100 * 4), width: 100, height: 100 }
    drawLand(img, view, 1, mask, 1)
    const px = (x: number, y: number) => {
      const i = (Math.round(y) * 100 + Math.round(x)) * 4
      return [img.data[i], img.data[i + 1], img.data[i + 2], img.data[i + 3]]
    }
    const water = projectV(toVec(56.8, 26), view)
    const land = projectV(toVec(57.2, 26), view)
    const [wr, , wb, wa] = px(water.x, water.y)
    const [lr, , lb] = px(land.x, land.y)
    expect(wa).toBe(255)
    expect(wb).toBeGreaterThan(wr) // agua: azul
    expect(lr).toBeGreaterThan(lb) // tierra: tono arena
    const small = { data: new Uint8ClampedArray(40 * 40 * 4), width: 40, height: 40 }
    drawLand(small, { cx: 10, cy: 10, r: 8, yaw: 0, tilt: 0 }, 2, mask, 1)
    expect(small.data[(20 * 40 + 20) * 4 + 3]).toBe(255) // centro del disco
    expect(small.data[3]).toBe(0) // esquina, fuera del disco
  })

  it('el trayecto guardado se corta donde un tramo cruza tierra, no se une a ciegas', () => {
    const land = (lon: number, lat: number) => (lon > 56 && lon < 57 && lat > 26 ? 1 : 0)
    const parts = splitOnLand(
      [
        [25.5, 55.0],
        [25.6, 55.5],
        [26.5, 55.8], // el siguiente tramo pasa por tierra (hueco en los datos)
        [26.5, 57.5],
        [26.0, 57.8],
      ],
      land,
    )
    expect(parts).toEqual([
      [
        [25.5, 55.0],
        [25.6, 55.5],
        [26.5, 55.8],
      ],
      [
        [26.5, 57.5],
        [26.0, 57.8],
      ],
    ])
    // Un punto en el muelle (en tierra) no corta el tramo que llega a él.
    const dock = (lon: number) => (lon > 55.99 ? 1 : 0)
    expect(
      splitOnLand(
        [
          [25, 55.5],
          [25, 56],
        ],
        dock,
      ),
    ).toHaveLength(1)
  })

  it('el código de la terminal nunca importa fixtures de e2e (buques DEMO solo en tests)', () => {
    const files = import.meta.glob(
      ['./**/*.ts', './**/*.tsx', '!./**/*.test.ts', '!./**/*.test.tsx'],
      {
        query: '?raw',
        import: 'default',
        eager: true,
      },
    ) as Record<string, string>
    expect(Object.keys(files).length).toBeGreaterThan(50)
    const bad = Object.entries(files)
      .filter(([, src]) => /e2e\/fixtures|DEMO (VLCC|SUEZMAX)/.test(src))
      .map(([f]) => f)
    expect(bad).toEqual([])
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
  it('la prop focus centra el globo en el paso, y espera a que el paso llegue (#1114)', () => {
    const gate = { id: 'chokepoint1', name: 'Canal de Suez', lon: 32.4, lat: 30.4 }
    const props = {
      vessels: [],
      ports: [],
      tracks: new Map(),
      selected: null,
      onSelect: () => {},
      now: 0,
      label: 'globo',
      motion: 'reduced' as const,
      focus: { id: 'chokepoint1', seq: 0 },
    }
    const { container, rerender } = render(<AisGlobe {...props} chokepoints={[]} />)
    const globe = container.querySelector('[data-ais-globe]')!
    expect(globe).not.toHaveAttribute('data-center') // sin el paso, no se inventa un centro
    rerender(<AisGlobe {...props} chokepoints={[{ ...gate, state: 'normal' }]} />)
    expect(globe).toHaveAttribute('data-center', '32.4,30.4')
  })

  it('con Energía abierta, el código de la paleta mueve el globo a otro paso (#1114)', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('x', { status: 503 })) as unknown as typeof fetch,
    )
    render(<EnergyRoutes motion="reduced" />)
    const globe = document.querySelector('[data-ais-globe]')!
    expect(globe).not.toHaveAttribute('data-center')
    act(() => focusChokepoint('chokepoint5'))
    expect(globe).toHaveAttribute('data-center', '101.4,2.6')
    act(() => focusChokepoint('chokepoint6'))
    expect(globe).toHaveAttribute('data-center', '56.4,26.6')
    clearFocusedChokepoint()
  })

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

  it('presencia GFW: apagada no se pide; prendida muestra atraso y atribución con enlace', async () => {
    const presence = {
      as_of: '2026-12-20T06:00:00Z',
      source: {
        citation: 'Powered by Global Fishing Watch',
        url: 'https://globalfishingwatch.org',
        license: 'CC BY-NC 4.0',
        delay: 'atraso de 3 a 4 días',
      },
      cell_deg: 0.1,
      hours_max: 6,
      chokepoints: [
        {
          chokepoint_id: 'chokepoint6',
          name: 'Estrecho de Ormuz',
          date: '2026-12-16',
          available_at: '2026-12-20T04:00:00Z',
          dataset: 'public-global-presence:v3.0',
          hours_total: 7.5,
          cells: [
            { lat: 26.5, lon: 56.4, hours: 6, vessels: 3 },
            { lat: 26.6, lon: 56.4, hours: 1.5, vessels: 1 },
          ],
        },
      ],
    }
    const fetch = gateway({
      '/api/v1/chokepoints/presence': () => new Response(JSON.stringify(presence), { status: 200 }),
    })
    render(<EnergyRoutes motion="reduced" />)
    await screen.findByText('3 buques marcados en el globo de 3 recibidos.')
    const asked = () =>
      fetch.mock.calls.some(([u]) => String(u).startsWith('/api/v1/chokepoints/presence'))
    expect(asked()).toBe(false)
    fireEvent.click(screen.getByRole('button', { name: /Presencia GFW, atraso 3–4 días/ }))
    const link = await screen.findByRole('link', { name: 'Powered by Global Fishing Watch' })
    expect(link).toHaveAttribute('href', 'https://globalfishingwatch.org')
    expect(link.closest('p')).toHaveTextContent(/atraso de 3 a 4 días/)
    expect(link.closest('p')).toHaveTextContent(/no una señal/)
    expect(asked()).toBe(true)
    expect(localStorage.getItem('cfds.energy.ais.gfw-presence')).toBe('true')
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
