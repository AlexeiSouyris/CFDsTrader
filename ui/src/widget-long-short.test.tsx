/**
 * Lección 1.2 (#925): el resultado de la posición de ejemplo lo pide al motor y muestra lo que
 * vuelve; la UI no hace la cuenta.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { LongShortWidget } from '@/components/academy-widgets/long-short'

const posts: Record<string, string>[] = []

beforeEach(() => {
  vi.useFakeTimers()
  posts.length = 0
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path !== '/api/v1/academy/widgets/position_pnl' || init?.method !== 'POST')
        return new Response('sin ruta', { status: 404 })
      const req = JSON.parse(String(init.body)) as Record<string, string>
      posts.push(req)
      // respuesta fija del «motor» de prueba: el test mira que se muestre tal cual
      return Response.json({ ...req, points: '-40', result: '-80.5' })
    }),
  )
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const settle = async () => {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(200)
  })
}

describe('posición larga o corta (lección 1.2, #925)', () => {
  it('pide al motor con el lado, el tamaño, la entrada y la salida, y muestra su respuesta', async () => {
    render(<LongShortWidget />)
    await settle()
    expect(posts.at(-1)).toEqual({ side: 'long', size: '2', entry: '6000', exit: '6025' })
    expect(screen.getByText('−80,5 €')).toBeInTheDocument()
    expect(screen.getByText('−40')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Corto' }))
    fireEvent.change(screen.getByRole('slider', { name: /Precio de salida/ }), {
      target: { value: '5950' },
    })
    fireEvent.change(screen.getByRole('textbox', { name: /Tamaño/ }), { target: { value: '0,5' } })
    await settle()
    expect(posts.at(-1)).toEqual({ side: 'short', size: '0.5', entry: '6000', exit: '5950' })
  })

  it('el deslizador se queda en ±100 puntos de la entrada y nunca baja de cero', async () => {
    render(<LongShortWidget />)
    const entry = screen.getByRole('textbox', { name: 'Entrada' })
    fireEvent.change(entry, { target: { value: '40' } })
    const slider = screen.getByRole('slider', { name: /Precio de salida/ })
    expect(slider).toHaveAttribute('min', '0')
    expect(slider).toHaveAttribute('max', '140')
    await settle()
    expect(posts.at(-1)).toMatchObject({ entry: '40', exit: '140' })
  })

  it('con un dato inválido no pregunta y lo dice; sin el motor no inventa un resultado', async () => {
    render(<LongShortWidget />)
    fireEvent.change(screen.getByRole('textbox', { name: 'Entrada' }), { target: { value: 'x' } })
    await settle()
    expect(posts).toHaveLength(0)
    expect(screen.getByRole('alert')).toHaveTextContent('Escribí una entrada y un tamaño')

    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 502 })),
    )
    fireEvent.change(screen.getByRole('textbox', { name: 'Entrada' }), {
      target: { value: '6000' },
    })
    await settle()
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudo calcular en el motor')
    expect(screen.queryByText(/€$/)).toBeNull()
  })
})
