/**
 * Lección 0.3 (#925): el recorrido por los candados sale del catálogo y del progreso del motor.
 */
import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import catalogFixture from '../e2e/fixtures/academy-catalog.json'
import docFixture from '../e2e/fixtures/academy-lesson-doc.json'
import progressFixture from '../e2e/fixtures/academy-progress.json'
import { resetAcademy } from '@/lib/academy-api'
import type { AcademyCatalog, AcademyProgress } from '@/lib/academy-contracts'
import { tourStops } from '@/lib/academy-tour'
import { AcademyView } from '@/views/academy'

const CATALOG = catalogFixture as AcademyCatalog
/** El progreso de prueba con la watchlist abierta a mano. */
const PROGRESS: AcademyProgress = {
  ...(progressFixture as AcademyProgress),
  tools: (progressFixture as AcademyProgress).tools.map((t) =>
    t.tool_id === 'tool.watchlist' ? { ...t, unlocked: true, by: 'override' } : t,
  ) as AcademyProgress['tools'],
}

beforeEach(() => {
  resetAcademy()
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path === '/api/v1/academy/catalog') return Response.json(CATALOG)
      if (path === '/api/v1/academy/progress') return Response.json(PROGRESS)
      if (/^\/api\/v1\/academy\/lessons\/[\d.]+\/doc$/.test(path)) return Response.json(docFixture)
      return new Response('sin ruta', { status: 404 })
    }),
  )
})
afterEach(() => vi.unstubAllGlobals())

describe('recorrido por los candados (lección 0.3, #925)', () => {
  it('una parada por lección que abre algo, en el orden del temario, con todas las herramientas', () => {
    const stops = tourStops(CATALOG, PROGRESS)
    expect(stops.flatMap((s) => s.tools.map((t) => t.id)).sort()).toEqual(
      CATALOG.tools.map((t) => t.id).sort(),
    )
    const order = CATALOG.levels.flatMap((l) => l.lessons.map((x) => x.id))
    const idx = stops.map((s) => order.indexOf(s.lesson.id))
    expect(idx).toEqual([...idx].sort((a, b) => a - b))
    expect(stops[0]!.tools.find((t) => t.id === 'tool.watchlist')).toMatchObject({
      unlocked: true,
      byHand: true,
    })
  })

  it('se ve en la lección 0.3, avanza parada por parada y cada una lleva a su lección', async () => {
    render(<AcademyView />)
    const map = await screen.findByRole('navigation', { name: 'Mapa de niveles' })
    fireEvent.click(within(map).getByRole('button', { name: /Cómo se usa la Academia/ }))
    const tour = await screen.findByRole('region', { name: 'Recorrido por los candados' })
    const stops = tourStops(CATALOG, PROGRESS)
    expect(tour).toHaveTextContent(`Parada 1 de ${stops.length}`)
    expect(within(tour).getByText('abierta a mano')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Anterior' })).toBeDisabled()
    const seen = new Set<string>()
    for (let i = 0; i < stops.length; i++) {
      tour
        .querySelectorAll('[data-tour-tool]')
        .forEach((e) => seen.add(e.getAttribute('data-tour-tool')!))
      if (i < stops.length - 1) fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }))
    }
    expect(seen.size).toBe(CATALOG.tools.length)
    expect(screen.getByRole('button', { name: 'Siguiente' })).toBeDisabled()
    const last = stops.at(-1)!.lesson
    fireEvent.click(within(tour).getByRole('link', { name: `Ir a la lección ${last.id}` }))
    expect(
      await screen.findByRole('heading', { level: 2, name: new RegExp(last.title) }),
    ).toBeInTheDocument()
  })
})
