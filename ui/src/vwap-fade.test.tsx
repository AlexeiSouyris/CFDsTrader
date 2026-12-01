import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { VwapFadeStepper } from '@/components/academy-widgets/vwap-fade'
import { LESSON_WIDGETS } from '@/components/academy-widgets/registry'
import { takeFocusedLesson } from '@/lib/academy-locks'

describe('paso a paso del fade de la desviación VWAP (11.8, #1089)', () => {
  afterEach(() => vi.useRealTimers())

  it('está registrado en la lección 11.8', () => {
    expect(Object.keys(LESSON_WIDGETS)).toContain('11.8')
  })

  it('avanza solo por los cuatro pasos en orden y vuelve a empezar', () => {
    vi.useFakeTimers()
    render(<VwapFadeStepper />)
    const current = () =>
      screen.getAllByRole('button').find((b) => b.getAttribute('aria-current') === 'step')
    expect(current()).toHaveTextContent('Régimen')
    for (const name of ['Ubicación', 'Confirmación', 'Objetivo', 'Régimen']) {
      act(() => vi.advanceTimersByTime(4200))
      expect(current()).toHaveTextContent(name)
    }
  })

  it('a mano se pausa; cada paso dice qué dato falta y lleva a su lección', () => {
    render(<VwapFadeStepper />)
    fireEvent.click(screen.getByRole('button', { name: /Confirmación/ }))
    expect(screen.getByRole('button', { name: 'Reproducir' })).toBeInTheDocument()
    expect(screen.getByText(/¿Lo tenemos\? en parte\./)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('link', { name: /Ir a la lección 11\.4/ }))
    expect(takeFocusedLesson()).toBe('11.4')
    fireEvent.click(screen.getByRole('button', { name: 'Anterior' }))
    fireEvent.click(screen.getByRole('button', { name: 'Anterior' }))
    expect(screen.getByText(/¿Lo tenemos\? no\./)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('link', { name: /Ir a la lección 11\.3/ }))
    expect(takeFocusedLesson()).toBe('11.3')
    expect(screen.getByRole('img', { name: /Dibujo de ejemplo/ })).toBeInTheDocument()
  })
})
