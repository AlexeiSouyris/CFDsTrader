/**
 * «Paso a paso» de la Academia (#887): avanza, retrocede, reproduce solo y respeta los guiones.
 * Los guiones son ilustraciones; acá se revisa que sean coherentes (velas válidas, marcas sobre
 * velas que se ven), no que detecten nada: eso lo hace el motor.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { LessonWalkthrough, STEP_MS } from '@/components/ui/lesson-walkthrough'
import { LESSON_SCENES, type SceneMark } from '@/lib/academy-scenes'

afterEach(() => vi.useRealTimers())

const bars = (m: SceneMark): number[] => {
  switch (m.kind) {
    case 'ring':
    case 'tag':
    case 'cursor':
    case 'bubble':
      return [m.bar]
    case 'brace':
    case 'zone':
      return [m.from, m.to]
    case 'segment':
      return [m.a[0], m.b[0]]
    case 'profile':
      return []
    case 'hline':
      return [m.from, m.to].filter((b): b is number => b !== undefined)
  }
}

describe('guiones de la Academia', () => {
  for (const [lesson, scenes] of Object.entries(LESSON_SCENES))
    for (const scene of scenes)
      it(`${lesson} · ${scene.title}: velas válidas y marcas sobre velas visibles`, () => {
        for (const c of scene.candles) {
          expect(c.h).toBeGreaterThanOrEqual(Math.max(c.o, c.c))
          expect(c.l).toBeLessThanOrEqual(Math.min(c.o, c.c))
        }
        expect(scene.steps.length).toBeGreaterThan(0)
        for (const s of scene.steps) {
          expect(s.show).toBeGreaterThan(0)
          expect(s.show).toBeLessThanOrEqual(scene.candles.length)
          expect(s.caption.length).toBeGreaterThan(10)
          for (const m of s.marks) for (const b of bars(m)) expect(b).toBeLessThanOrEqual(s.show)
        }
      })

  it('ningún guion promete resultados', () => {
    const text = JSON.stringify(LESSON_SCENES).toLowerCase()
    for (const w of ['seguro', 'garantiz', 'siempre gana', 'sin riesgo'])
      expect(text).not.toContain(w)
  })
})

describe('LessonWalkthrough', () => {
  const scenes = LESSON_SCENES['4.1']!

  it('arranca en el primer paso, avanza y retrocede', () => {
    const { container } = render(<LessonWalkthrough scenes={scenes} />)
    expect(screen.getByText(/1\/6/)).toBeInTheDocument()
    expect(container.querySelectorAll('[data-bar]')).toHaveLength(3)
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }))
    expect(screen.getByText(/2\/6/)).toBeInTheDocument()
    expect(container.querySelectorAll('[data-bar]')).toHaveLength(4)
    expect(screen.getByRole('button', { name: 'Anterior' })).toBeEnabled()
    fireEvent.click(screen.getByRole('button', { name: 'Anterior' }))
    expect(screen.getByRole('button', { name: 'Anterior' })).toBeDisabled()
  })

  it('reproducir avanza solo hasta el final y se detiene', () => {
    vi.useFakeTimers()
    render(<LessonWalkthrough scenes={scenes} />)
    fireEvent.click(screen.getByRole('button', { name: 'Reproducir' }))
    for (let k = 0; k < 6; k++)
      act(() => {
        vi.advanceTimersByTime(STEP_MS)
      })
    expect(screen.getByText(/6\/6/)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Ver de nuevo' })).toBeInTheDocument()
  })

  it('cambia de escena y vuelve al primer paso', () => {
    render(<LessonWalkthrough scenes={scenes} />)
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }))
    fireEvent.click(screen.getByRole('button', { name: 'Fijar un bajo' }))
    expect(screen.getByText(/1\/4/)).toBeInTheDocument()
    expect(screen.getByText(/espejo, con los mínimos/)).toBeInTheDocument()
  })

  it('con volumen dibuja una barra de volumen por vela visible (11.4)', () => {
    const { container } = render(<LessonWalkthrough scenes={LESSON_SCENES['11.4']!} />)
    expect(container.querySelectorAll('[data-volume]')).toHaveLength(9)
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }))
    expect(container.querySelectorAll('[data-volume]')).toHaveLength(10)
  })

  it('las burbujas de trades grandes de 11.4 se dibujan y dicen que son sintéticas', () => {
    const scenes = LESSON_SCENES['11.4']!
    const burbujas = scenes.find((s) => s.id === 'burbujas')!
    expect(burbujas.title).toMatch(/sintético/)
    expect(burbujas.steps[0]!.caption).toMatch(/DATOS SINTÉTICOS/)
    const { container } = render(<LessonWalkthrough scenes={[burbujas]} />)
    fireEvent.click(screen.getByRole('button', { name: 'Siguiente' }))
    expect(container.querySelectorAll('[data-mark="bubble"]').length).toBeGreaterThanOrEqual(3)
    expect(screen.getByText('112')).toBeInTheDocument()
  })

  it('sin volumen no dibuja barras de volumen', () => {
    const { container } = render(<LessonWalkthrough scenes={scenes} />)
    expect(container.querySelectorAll('[data-volume]')).toHaveLength(0)
  })
})
