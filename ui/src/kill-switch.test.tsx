import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import type { OpsStatus } from '@/lib/ops-api'
import { OperationView } from '@/views/operation'

const READY: OpsStatus = {
  as_of: '2026-11-29T10:00:00Z',
  mode: 'paper',
  gate: 'ready',
  accepting_orders: true,
  account: {
    kill_switch: { active: false },
    daily_loss_used_pct: '0',
    daily_loss_limit_pct: '3',
    leverage: '0',
    open_positions: 0,
    max_positions: 5,
  },
  last_reconcile: null,
}

const KILLED: OpsStatus = {
  ...READY,
  accepting_orders: false,
  account: {
    ...READY.account!,
    kill_switch: { active: true, reason: 'Manual: prueba', since: '2026-11-29T10:01:00Z' },
  },
}

/** Gateway falso: `killed` cambia a true cuando llega el POST del kill switch. */
function gateway(postStatus = 200) {
  let killed = false
  const posts: unknown[] = []
  const fetch = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const url = String(input)
    const json = (b: unknown) => new Response(JSON.stringify(b), { status: 200 })
    if (url === '/api/v1/paper/kill-switch') {
      posts.push(JSON.parse(String(init?.body)))
      if (postStatus !== 200) return new Response('ya estaba activo', { status: postStatus })
      killed = true
      return json({})
    }
    if (url === '/api/v1/ops/status') return json(killed ? KILLED : READY)
    if (url === '/api/v1/ops/events') return json([])
    return new Response('', { status: 502 })
  })
  vi.stubGlobal('fetch', fetch)
  return posts
}

const button = () => screen.findByRole('button', { name: /Activar kill switch/i })

describe('kill switch manual (#869)', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    localStorage.clear()
  })

  it('primero avisa; cancelar no manda nada', async () => {
    const posts = gateway()
    render(<OperationView />)
    fireEvent.click(await button())
    const dialog = screen.getByRole('alertdialog', { name: /¿Activar el kill switch\?/ })
    expect(dialog).toHaveTextContent('deja de aceptar órdenes nuevas')
    expect(dialog).toHaveTextContent('No se puede deshacer desde la terminal')
    fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(screen.queryByRole('alertdialog')).toBeNull()
    fireEvent.click(await button())
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByRole('alertdialog')).toBeNull()
    expect(posts).toEqual([])
  })

  it('confirmar lo activa con confirm=true y el estado pasa a ACTIVO', async () => {
    const posts = gateway()
    render(<OperationView />)
    fireEvent.click(await button())
    fireEvent.change(screen.getByLabelText(/Motivo/), { target: { value: 'prueba' } })
    fireEvent.click(screen.getByRole('button', { name: 'Sí, activar el kill switch' }))
    await waitFor(() => expect(posts).toEqual([{ confirm: true, reason: 'prueba' }]))
    await screen.findByText(/Kill switch activo: no se opera/i)
    expect(screen.queryByRole('button', { name: /Activar kill switch/i })).toBeNull()
    // Sigue sin haber un control para desactivarlo.
    const controls = screen.queryAllByRole('button').map((b) => b.textContent ?? '')
    expect(controls.filter((t) => /reinici|reset|desactiv|liberar/i.test(t))).toEqual([])
  })

  it('si el gateway lo rechaza, lo dice y no cierra el aviso', async () => {
    gateway(409)
    render(<OperationView />)
    fireEvent.click(await button())
    fireEvent.click(screen.getByRole('button', { name: 'Sí, activar el kill switch' }))
    expect(await screen.findByText(/No se pudo activar/)).toHaveTextContent('409')
    expect(screen.getByRole('alertdialog')).toBeInTheDocument()
  })
})
