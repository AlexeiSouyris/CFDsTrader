/**
 * Costos previstos (#922, `ticket_costs.v1`): la columna de costos del ticket y la calculadora.
 * Los números son **de prueba** y los manda el gateway falso: la UI los muestra sin hacer cuentas.
 * Candados: `tool.ticket_costs` (lección 2.1) y `tool.cost_calculator` (lección 2.4).
 */
import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import catalogFixture from '../e2e/fixtures/academy-catalog.json'
import progressFixture from '../e2e/fixtures/academy-progress.json'
import { CostBreakdown, CostCalculator } from '@/components/ui/ticket-costs'
import { resetAcademy } from '@/lib/academy-api'
import type { AcademyProgress } from '@/lib/academy-contracts'

import type { Order, TicketCosts, TicketVerdict } from '@/lib/paper-contracts'
import { CURRENT_MEMBER, PAPER_ACCOUNT } from '@/mocks'
import { TerminalView } from '@/views/terminal'

const COSTS: TicketCosts = {
  instrument_id: 'US100',
  side: 'long',
  size: '2.5',
  reference: '100.0',
  price_given: false,
  nights: 0,
  benchmark_pct: '1.93',
  admin_fee_pct: '2.5',
  spread_points: '1.6',
  slippage_points: '0.26',
  spread: '4',
  slippage: '1.3',
  commission: '0',
  funding_per_night: '0.0303',
  funding: '0',
  total: '5.3',
  total_points: '2.12',
  total_account: '5.3',
  as_of: '2026-11-23T10:00:00Z',
}

const verdictFor = (o: Order): TicketVerdict => ({
  order_id: o.order_id,
  accepted: true,
  rejection: null,
  reference: '100.0',
  size: '2.5',
  risk: '50.00',
  risk_pct: '0.50',
  leverage: '1.2',
  margin: '400.00',
  leverage_capped: false,
  as_of: '2026-11-23T10:00:00Z',
})

const CATALOG = {
  default_instrument: 'US100',
  default_timeframe: '15m',
  timeframes: ['15m', '1h', '1d'],
  instruments: ['US100', 'US30'].map((id) => ({
    id,
    name: id,
    asset_class: 'index',
    currency: 'EUR',
    exchange_timezone: 'America/New_York',
  })),
}

const COST_TOOLS = new Set(['tool.ticket_costs', 'tool.cost_calculator'])

/** Progreso de prueba: las dos herramientas de costos abiertas o cerradas. */
const progress = (open: boolean): AcademyProgress => {
  const base = progressFixture as AcademyProgress
  return {
    ...base,
    tools: base.tools.map((t) =>
      COST_TOOLS.has(t.tool_id)
        ? open
          ? { ...t, unlocked: true as const, by: 'override' as const }
          : { ...t, unlocked: false as const, by: null }
        : // el ticket de paper (lección 7.3) siempre abierto: acá se prueban los costos
          t.tool_id === 'tool.paper_ticket'
          ? { ...t, unlocked: true as const, by: 'override' as const }
          : t,
    ),
  }
}

/** Gateway falso: instrumentos, cuenta, preview, costos y (si se pasa) la Academia. */
function gateway(academy: AcademyProgress | null, costsStatus = 200) {
  const urls: string[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const url = String(input)
      urls.push(url)
      const path = new URL(url, 'http://ui.test').pathname
      const json = (b: unknown) => Response.json(b)
      if (academy && path === '/api/v1/academy/catalog') return json(catalogFixture)
      if (academy && path === '/api/v1/academy/progress') return json(academy)
      if (path === '/api/v1/instruments') return json(CATALOG)
      if (path === '/api/v1/paper/account') return json({ ...PAPER_ACCOUNT, open_positions: 0 })
      if (path === '/api/v1/paper/positions') return json([])
      if (path === '/api/v1/paper/preview')
        return json(verdictFor(JSON.parse(String(init?.body)) as Order))
      if (path === '/api/v1/paper/costs')
        return costsStatus === 200
          ? json(COSTS)
          : new Response('todavía no hay tipo de referencia publicado', { status: costsStatus })
      return new Response('ruta desconocida', { status: 404 })
    }),
  )
  return { costCalls: () => urls.filter((u) => u.startsWith('/api/v1/paper/costs')) }
}

async function validate() {
  await screen.findByText('simulación · broker simulado')
  const form = await screen.findByRole('form', { name: 'Ticket de orden' })
  fireEvent.change(within(form).getByLabelText(/Stop/), { target: { value: '99,5' } })
  fireEvent.click(within(form).getByRole('button', { name: /Validar con el motor/ }))
  await within(form).findByRole('region', { name: 'Validación de riesgo del motor' })
  return form
}

beforeEach(() => resetAcademy())
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  localStorage.clear()
})

describe('desglose de costos del motor', () => {
  it('muestra lo que manda el motor, con la financiación con signo', () => {
    render(
      <CostBreakdown
        costs={{ ...COSTS, nights: 3, funding: '-0.09', funding_per_night: '-0.03', total: '5.21' }}
        title="Costos"
      />,
    )
    const box = screen.getByRole('region', { name: 'Costos' })
    expect(box).toHaveTextContent('Spread (1,6 pts)4,00')
    expect(box).toHaveTextContent('Slippage (2 × 0,26 pts)1,30')
    expect(box).toHaveTextContent('Financiación por noche−0,03')
    expect(box).toHaveTextContent('Financiación de 3 noches−0,09')
    expect(box).toHaveTextContent('5,21')
    expect(box).toHaveTextContent('5,30 € en la cuenta')
    expect(box).not.toHaveTextContent(/gananc/i)
  })

  it('sin tipo de cambio no inventa el total en la cuenta', () => {
    render(<CostBreakdown costs={{ ...COSTS, total_account: null }} title="Costos" />)
    const box = screen.getByRole('region', { name: 'Costos' })
    expect(box).not.toHaveTextContent('€ en la cuenta')
    expect(box).toHaveTextContent('Sin tipo de cambio publicado')
  })
})

describe('columna de costos del ticket (tool.ticket_costs)', () => {
  it('con el tamaño aceptado pide los costos al motor y los muestra', async () => {
    const gw = gateway(progress(true))
    render(<TerminalView member={CURRENT_MEMBER} />)
    const form = await validate()
    const costs = await within(form).findByRole('region', {
      name: 'Costos previstos (ida y vuelta)',
    })
    expect(costs).toHaveTextContent('5,30')
    const [url] = gw.costCalls()
    const q = new URL(url, 'http://ui.test').searchParams
    expect(Object.fromEntries(q)).toEqual({
      instrument_id: 'US100',
      side: 'long',
      size: '2.5',
      nights: '0',
    })
  })

  it('un error del motor se muestra, sin inventar costos', async () => {
    gateway(progress(true), 409)
    render(<TerminalView member={CURRENT_MEMBER} />)
    const form = await validate()
    expect(await within(form).findByText('No se pudieron pedir los costos.')).toBeVisible()
    expect(within(form).queryByRole('region', { name: /Costos previstos/ })).toBeNull()
  })

  it('cerrada, dice qué lección la abre y no pide costos', async () => {
    const gw = gateway(progress(false))
    render(<TerminalView member={CURRENT_MEMBER} />)
    const form = await validate()
    expect(
      await within(form).findByText(
        /Columna de costos del ticket: se desbloquea en la lección 2\.1/,
      ),
    ).toBeVisible()
    expect(gw.costCalls()).toEqual([])
  })
})

describe('calculadora de costos (tool.cost_calculator)', () => {
  const fetchOk = () => vi.fn(async () => COSTS)

  it('manda el pedido leído del formulario y muestra la respuesta del motor', async () => {
    const fetch = fetchOk()
    render(
      <CostCalculator
        instruments={['US100', 'US30']}
        initialInstrument="US100"
        maxNights={365}
        fetch={fetch}
      />,
    )
    const form = screen.getByRole('form', { name: 'Calculadora de costos' })
    fireEvent.click(within(form).getByRole('button', { name: 'Corto' }))
    fireEvent.change(within(form).getByLabelText(/Tamaño/), { target: { value: '2,5' } })
    fireEvent.change(within(form).getByLabelText(/Noches/), { target: { value: '3' } })
    fireEvent.change(within(form).getByLabelText(/Precio/), { target: { value: '24.800,5' } })
    fireEvent.click(within(form).getByRole('button', { name: 'Calcular costos' }))
    expect(
      await within(form).findByRole('region', { name: 'Costos calculados por el motor' }),
    ).toHaveTextContent('5,30')
    expect(fetch).toHaveBeenCalledWith({
      instrument_id: 'US100',
      side: 'short',
      size: '2.5',
      nights: 3,
      price: '24800.5',
    })
  })

  it('valida el formulario antes de llamar al motor', () => {
    const fetch = fetchOk()
    render(
      <CostCalculator
        instruments={['US100']}
        initialInstrument="US100"
        maxNights={30}
        fetch={fetch}
      />,
    )
    const form = screen.getByRole('form', { name: 'Calculadora de costos' })
    const calc = () =>
      fireEvent.click(within(form).getByRole('button', { name: 'Calcular costos' }))
    fireEvent.change(within(form).getByLabelText(/Tamaño/), { target: { value: '0' } })
    calc()
    expect(within(form).getByRole('alert')).toHaveTextContent('El tamaño tiene que ser')
    fireEvent.change(within(form).getByLabelText(/Tamaño/), { target: { value: '1' } })
    fireEvent.change(within(form).getByLabelText(/Noches/), { target: { value: '-1' } })
    calc()
    expect(within(form).getByRole('alert')).toHaveTextContent('Las noches tienen que ser')
    fireEvent.change(within(form).getByLabelText(/Noches/), { target: { value: '31' } })
    calc()
    expect(within(form).getByRole('alert')).toHaveTextContent('Como mucho 30 noches')
    fireEvent.change(within(form).getByLabelText(/Noches/), { target: { value: '0' } })
    fireEvent.change(within(form).getByLabelText(/Precio/), { target: { value: 'abc' } })
    calc()
    expect(within(form).getByRole('alert')).toHaveTextContent('El precio tiene que ser')
    expect(fetch).not.toHaveBeenCalled()
  })

  it('sin gateway dice que no hay costos (la UI no los calcula)', async () => {
    render(
      <CostCalculator instruments={['US100']} initialInstrument="US100" fetch={async () => null} />,
    )
    fireEvent.click(screen.getByRole('button', { name: 'Calcular costos' }))
    expect(await screen.findByText(/Sin gateway no hay costos/)).toBeVisible()
  })

  it('en la terminal: cerrada en la lección 2.4, abierta pide al motor', async () => {
    const open = async () => {
      await screen.findByText('simulación · broker simulado')
      const summary = screen.getByText('Calculadora de costos', { selector: 'summary' })
      const details = summary.closest('details')!
      details.open = true
      fireEvent(details, new Event('toggle'))
    }
    gateway(progress(false))
    const { unmount } = render(<TerminalView member={CURRENT_MEMBER} />)
    await open()
    expect(
      await screen.findByRole('group', { name: 'Calculadora de costos, bloqueada' }),
    ).toBeInTheDocument()
    unmount()
    resetAcademy()

    const gw = gateway(progress(true))
    render(<TerminalView member={CURRENT_MEMBER} />)
    await open()
    const calc = await screen.findByRole('form', { name: 'Calculadora de costos' })
    await vi.waitFor(() => expect(calc.closest('[data-tool-lock]')).toBeNull())
    fireEvent.click(within(calc).getByRole('button', { name: 'Calcular costos' }))
    await vi.waitFor(() => expect(gw.costCalls()).toHaveLength(1))
    expect(gw.costCalls()[0]).toContain('instrument_id=US100')
  })
})
