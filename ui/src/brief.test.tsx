import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import brief from '../e2e/fixtures/daily-brief.json'
import { briefParts, type DailyBrief } from '@/lib/brief-api'
import { BriefView } from '@/views/brief'

const BRIEF = brief as DailyBrief

afterEach(() => vi.unstubAllGlobals())

describe('Brief diario (#1123)', () => {
  it('parte el texto en texto y citas', () => {
    expect(briefParts('Sube [1][2]. Baja [3].')).toEqual([
      { kind: 'text', text: 'Sube ' },
      { kind: 'cite', n: 1 },
      { kind: 'cite', n: 2 },
      { kind: 'text', text: '. Baja ' },
      { kind: 'cite', n: 3 },
      { kind: 'text', text: '.' },
    ])
  })

  it('muestra el texto con cada [n] enlazado a su dato y el aviso', async () => {
    const urls: string[] = []
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        urls.push(url)
        return new Response(JSON.stringify(BRIEF), { status: 200 })
      }),
    )
    render(<BriefView />)
    expect(await screen.findByText('Brief del 2026-11-26')).toBeInTheDocument()
    expect(urls[0]).toBe('/api/v1/brief')
    expect(screen.getByText(/No es una recomendación ni asesoramiento/)).toBeInTheDocument()
    const cite = screen.getByRole('button', { name: 'Hecho 3' })
    expect(cite).toHaveAttribute('title', BRIEF.facts[2].text)
    const fact = document.getElementById('brief-fact-3')!
    fact.scrollIntoView = vi.fn()
    fireEvent.click(cite)
    expect(document.activeElement).toBe(fact)
    expect(screen.getAllByRole('link', { name: 'Ver en Liquidez' })[0]).toHaveAttribute(
      'href',
      '#liquidez',
    )
  })

  it('pide otro día y dice si no hay', async () => {
    const urls: string[] = []
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) => {
        urls.push(url)
        return url.includes('date=')
          ? new Response('no hay', { status: 404 })
          : new Response(JSON.stringify(BRIEF), { status: 200 })
      }),
    )
    render(<BriefView />)
    await screen.findByText('Brief del 2026-11-26')
    fireEvent.change(screen.getByLabelText('Día'), { target: { value: '2026-11-20' } })
    expect(await screen.findByRole('alert')).toHaveTextContent('No hay brief de ese día.')
    await waitFor(() => expect(urls.at(-1)).toBe('/api/v1/brief?date=2026-11-20'))
  })

  it('sin brief guardado lo dice', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('', { status: 503 })),
    )
    render(<BriefView />)
    expect(await screen.findByRole('alert')).toHaveTextContent('Todavía no hay ningún brief')
  })
})
