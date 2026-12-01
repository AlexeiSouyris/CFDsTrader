import { act, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import alerts from '../e2e/fixtures/composite-alerts.json'
import { CompositeAlertNotifier, CompositeAlerts } from '@/components/ui/composite-alerts'
import type { GatewayCompositeAlerts } from '@/lib/composite-alerts-api'
import { clearRemoteCache } from '@/lib/liquidity-api'

const DATA = alerts as GatewayCompositeAlerts

const answer = (body: unknown) =>
  vi.fn(async () => new Response(JSON.stringify(body), { status: 200 })) as unknown as typeof fetch

beforeEach(() => localStorage.clear())
afterEach(() => {
  vi.unstubAllGlobals()
  clearRemoteCache()
})

describe('Alertas compuestas (#1121)', () => {
  it('el Diario muestra cada regla con sus condiciones y los avisos guardados', async () => {
    vi.stubGlobal('fetch', answer(DATA))
    render(<CompositeAlerts />)
    const rules = await screen.findByRole('list', { name: 'Reglas' })
    const first = within(rules)
      .getByText(/Tránsitos de Ormuz/)
      .closest('li')!
    expect(first).toHaveTextContent('no se cumple')
    expect(first).toHaveTextContent('valor -2.1')
    expect(rules).toHaveTextContent('VIX > 25 — sin dato')
    const events = screen.getByRole('list', { name: 'Avisos' })
    expect(events).toHaveTextContent('valor 1.4')
    expect(screen.getByText(/no crean, cambian ni frenan órdenes/)).toBeInTheDocument()
  })

  it('la primera vez no muestra avisos viejos; uno nuevo sale como toast', async () => {
    vi.stubGlobal('fetch', answer(DATA))
    const { unmount } = render(<CompositeAlertNotifier />)
    await act(async () => {
      await Promise.resolve()
    })
    await vi.waitFor(() => expect(localStorage.getItem('cfds.composite-alerts.seen')).toBe('3'))
    expect(screen.queryByRole('status')).toBeNull()
    unmount()
    clearRemoteCache()
    const next = {
      ...DATA,
      events: [{ ...DATA.events[0], seq: 4, rule_name: 'Regla nueva de prueba' }, ...DATA.events],
    }
    vi.stubGlobal('fetch', answer(next))
    render(<CompositeAlertNotifier />)
    const toast = await screen.findByRole('status')
    expect(toast).toHaveTextContent('Alerta compuesta: Regla nueva de prueba')
    expect(toast).toHaveTextContent('no una orden')
    expect(localStorage.getItem('cfds.composite-alerts.seen')).toBe('4')
  })
})
