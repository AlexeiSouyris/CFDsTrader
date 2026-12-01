import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { CopilotPanel } from '@/components/ui/copilot-panel'
import { applyEvent, splitLines, type CopilotEvent } from '@/lib/copilot-api'

afterEach(() => vi.unstubAllGlobals())

/** Una respuesta NDJSON en dos pedazos, cortada a mitad de una línea (como llega en streaming). */
function ndjson(events: CopilotEvent[], status = 200): Response {
  const text = events.map((e) => JSON.stringify(e)).join('\n') + '\n'
  const cut = Math.floor(text.length / 2)
  const enc = new TextEncoder()
  const body = new ReadableStream<Uint8Array>({
    start(c) {
      c.enqueue(enc.encode(text.slice(0, cut)))
      c.enqueue(enc.encode(text.slice(cut)))
      c.close()
    },
  })
  return new Response(body, { status, headers: { 'Content-Type': 'application/x-ndjson' } })
}

function ask(q: string) {
  fireEvent.click(screen.getByRole('button', { name: /Copiloto/ }))
  fireEvent.change(screen.getByLabelText('Pregunta'), { target: { value: q } })
  fireEvent.click(screen.getByRole('button', { name: 'Preguntar' }))
}

describe('Copiloto local (#1125)', () => {
  it('parte líneas y aplica eventos', () => {
    expect(splitLines('{"a":1}\n{"b"')).toEqual([['{"a":1}'], '{"b"'])
    const t = applyEvent(
      { role: 'assistant', sentences: [], reading: [], notice: null, error: null, done: false },
      { type: 'tool', name: 'brief', path: '/api/v1/brief', ok: true },
    )
    expect(t.reading).toEqual(['brief'])
  })

  it('muestra la respuesta con sus fuentes y marca lo sin verificar', async () => {
    const bodies: unknown[] = []
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init: RequestInit) => {
        expect(url).toBe('/api/v1/copilot/chat')
        bodies.push(JSON.parse(init.body as string))
        return ndjson([
          { type: 'tool', name: 'brief', path: '/api/v1/brief', ok: true },
          { type: 'text', text: 'El VIX cerró en 18.5 [brief].', sources: ['brief'], cited: true },
          { type: 'text', text: 'Todo va a estar bien.', sources: [], cited: false },
          { type: 'done', sources: [{ name: 'brief', path: '/api/v1/brief' }] },
        ])
      }),
    )
    render(<CopilotPanel view="energia" />)
    ask('¿Qué dice el brief?')
    expect(await screen.findByText('El VIX cerró en 18.5 [brief].')).toBeInTheDocument()
    expect(screen.getByText('(sin verificar)')).toBeInTheDocument()
    expect(await screen.findByRole('link', { name: 'Brief diario' })).toHaveAttribute(
      'href',
      '#brief',
    )
    expect(screen.getByText(/Leyó: Brief diario/)).toBeInTheDocument()
    expect(bodies[0]).toEqual({
      question: '¿Qué dice el brief?',
      screen: { view: 'energia' },
      history: [],
    })
  })

  it('muestra el rechazo del servicio', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () =>
        ndjson([
          { type: 'refused', text: 'No doy recomendaciones personales ni envío órdenes.' },
          { type: 'done', sources: [] },
        ]),
      ),
    )
    render(<CopilotPanel view="terminal" />)
    ask('Comprá US100')
    expect(await screen.findByRole('note')).toHaveTextContent('No doy recomendaciones')
  })

  it('el límite del gateway se ve como error y se puede volver a preguntar', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('', { status: 429 })),
    )
    render(<CopilotPanel view="inicio" />)
    ask('hola')
    expect(await screen.findByRole('alert')).toHaveTextContent('esperá un minuto')
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Preguntar' })).toBeInTheDocument(),
    )
  })
})
