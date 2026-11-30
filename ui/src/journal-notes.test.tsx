/**
 * Notas del Diario (#923): el candado `tool.journal_notes` (lección 3.4), guardar una nota y verla
 * en la lista. Gateway falso de prueba: las notas son de ejemplo, no datos reales.
 */
import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import catalogFixture from '../e2e/fixtures/academy-catalog.json'
import progressFixture from '../e2e/fixtures/academy-progress.json'
import { resetAcademy } from '@/lib/academy-api'
import type { AcademyCatalog, AcademyProgress } from '@/lib/academy-contracts'
import type { JournalNote, NoteDraft } from '@/lib/journal-api'
import { JournalView } from '@/views/journal'

const TOOL = 'tool.journal_notes'

const progress = (open: boolean): AcademyProgress => ({
  ...(progressFixture as AcademyProgress),
  tools: (progressFixture as AcademyProgress).tools.map((t) =>
    t.tool_id !== TOOL
      ? t
      : open
        ? { tool_id: TOOL, unlocked: true as const, by: 'lesson' as const, lesson_id: '3.4' }
        : { tool_id: TOOL, unlocked: false as const, by: null, lesson_id: '3.4' },
  ),
})

const OLD: JournalNote = {
  id: '0f8fad5b-d9cb-469f-a165-70867728950e',
  followed_plan: 'no',
  what_happened: 'Entré sin esperar el cierre.\nMe saltó el stop.',
  what_to_change: '',
  written_at: '2026-11-29T21:10:00Z',
}

/** Gateway de prueba con las notas en memoria; guarda lo que le llega en `posted`. */
function gateway(open: boolean, opts: { failPost?: boolean } = {}) {
  const notes: JournalNote[] = [OLD]
  const posted: NoteDraft[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path === '/api/v1/academy/catalog') return Response.json(catalogFixture as AcademyCatalog)
      if (path === '/api/v1/academy/progress') return Response.json(progress(open))
      if (path === '/api/v1/journal') return Response.json({ entries: [], limit: 100 })
      if (path === '/api/v1/journal/notes' && init?.method === 'POST') {
        if (opts.failPost) return new Response('falta la cabecera x-cfds-token', { status: 403 })
        const draft = JSON.parse(String(init.body)) as NoteDraft
        posted.push(draft)
        const note = { ...draft, written_at: '2026-11-30T18:04:05Z' }
        notes.unshift(note)
        return Response.json(note, { status: 201 })
      }
      if (path === '/api/v1/journal/notes') return Response.json({ notes, limit: 100 })
      return new Response('sin ruta', { status: 404 })
    }),
  )
  return posted
}

beforeEach(() => resetAcademy())
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  localStorage.clear()
})

describe('notas del Diario (#923)', () => {
  it('bloqueadas, se ven grises y llevan a la lección 3.4', async () => {
    gateway(false)
    render(<JournalView />)
    const [link] = await screen.findAllByRole('link', { name: 'Ir a la lección' })
    expect(link).toHaveAttribute('href', '#academia')
    expect(screen.getByRole('group', { name: /Notas del Diario, bloqueada/ })).toBeInTheDocument()
    expect(screen.getByText(/Se desbloquea en la lección 3\.4/)).toBeInTheDocument()
  })

  it('abiertas: muestra las guardadas y guarda una nueva, limpia, con un id UUID', async () => {
    const posted = gateway(true)
    render(<JournalView />)
    const list = await screen.findByRole('list', { name: 'Notas guardadas' })
    expect(within(list).getByText('No seguí el plan')).toBeInTheDocument()
    expect(within(list).getByText(/Me saltó el stop/)).toBeInTheDocument()

    const save = screen.getByRole('button', { name: 'Guardar nota' })
    expect(save).toBeDisabled()
    fireEvent.click(screen.getByRole('radio', { name: 'En parte' }))
    fireEvent.change(screen.getByRole('textbox', { name: '¿Qué pasó?' }), {
      target: { value: '  Esperé el cierre,\r\npero moví el stop.\t ' },
    })
    expect(save).toBeEnabled()
    fireEvent.click(save)

    expect(await screen.findByText('Nota guardada.')).toHaveAttribute('role', 'status')
    expect(posted).toHaveLength(1)
    expect(posted[0]).toEqual({
      id: expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/),
      followed_plan: 'partly',
      what_happened: 'Esperé el cierre,\npero moví el stop.',
      what_to_change: '',
    })
    // la lista se vuelve a pedir y la nueva queda primera
    await vi.waitFor(() =>
      expect(
        within(screen.getByRole('list', { name: 'Notas guardadas' })).getAllByRole('listitem'),
      ).toHaveLength(2),
    )
    const [first] = within(screen.getByRole('list', { name: 'Notas guardadas' })).getAllByRole(
      'listitem',
    )
    expect(first).toHaveTextContent('Seguí el plan en parte')
    // el formulario queda vacío para la próxima
    expect(screen.getByRole('textbox', { name: '¿Qué pasó?' })).toHaveValue('')
  })

  it('si el motor rechaza la nota, lo dice y no borra lo escrito', async () => {
    gateway(true, { failPost: true })
    render(<JournalView />)
    await screen.findByRole('list', { name: 'Notas guardadas' })
    fireEvent.click(screen.getByRole('radio', { name: 'Sí' }))
    fireEvent.change(screen.getByRole('textbox', { name: '¿Qué pasó?' }), {
      target: { value: 'Seguí el plan.' },
    })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar nota' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(/No se guardó la nota.*403/)
    expect(screen.getByRole('textbox', { name: '¿Qué pasó?' })).toHaveValue('Seguí el plan.')
  })
})
