import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import App from '@/App'
import { SalaView } from '@/views/sala'

const tiles = () => [...document.querySelectorAll<HTMLElement>('[data-sala-tile]')]
const focused = () =>
  document.querySelector<HTMLElement>('[data-sala-tile][data-focus]')?.dataset.salaTile

describe('Sala de Situación (#1076)', () => {
  afterEach(() => {
    localStorage.clear()
    vi.useRealTimers()
  })

  it('arma el mosaico con los nueve paneles y el foco en el primero', () => {
    render(<SalaView />)
    expect(tiles().map((t) => t.dataset.salaTile)).toEqual([
      'globo',
      'precios',
      'relojes',
      'pasos',
      'tension',
      'noticias',
      'riesgo',
      'alertas',
      'brief',
    ])
    expect(focused()).toBe('globo')
    expect(screen.getByRole('heading', { name: 'Relojes' })).toBeInTheDocument()
    // US10Y: sin fuente en el gateway, lo dice en vez de inventar un número
    expect(screen.getByText(/todavía no sirve el rendimiento/)).toBeInTheDocument()
  })

  it('el foco rota solo cada N segundos; espacio pausa y las flechas lo mueven', () => {
    vi.useFakeTimers()
    render(<SalaView />)
    act(() => vi.advanceTimersByTime(20_000))
    expect(focused()).toBe('precios')

    fireEvent.keyDown(window, { key: ' ' })
    act(() => vi.advanceTimersByTime(60_000))
    expect(focused()).toBe('precios')
    expect(screen.getByRole('button', { name: /Rotar el foco/ })).toHaveAttribute(
      'aria-pressed',
      'false',
    )

    fireEvent.keyDown(window, { key: 'ArrowRight' })
    expect(focused()).toBe('relojes')
    fireEvent.keyDown(window, { key: 'ArrowLeft' })
    fireEvent.keyDown(window, { key: 'ArrowLeft' })
    expect(focused()).toBe('globo')
    fireEvent.keyDown(window, { key: 'ArrowLeft' })
    expect(focused()).toBe('brief')
  })

  it('recuerda cada cuánto rota', () => {
    vi.useFakeTimers()
    const { unmount } = render(<SalaView />)
    const group = screen.getByRole('group', { name: 'Cada cuántos segundos rota el foco' })
    fireEvent.click(within(group).getByRole('button', { name: '10 s' }))
    unmount()
    render(<SalaView />)
    act(() => vi.advanceTimersByTime(10_000))
    expect(focused()).toBe('precios')
  })

  it('con movimiento reducido arranca en pausa', () => {
    vi.useFakeTimers()
    const original = window.matchMedia
    window.matchMedia = ((q: string) => ({
      ...original(q),
      matches: q.includes('reduce'),
    })) as typeof window.matchMedia
    try {
      render(<SalaView />)
      act(() => vi.advanceTimersByTime(60_000))
      expect(focused()).toBe('globo')
    } finally {
      window.matchMedia = original
    }
  })

  it('un clic en un panel le da el foco', () => {
    render(<SalaView />)
    fireEvent.click(tiles()[3])
    expect(focused()).toBe('pasos')
  })

  it('Esc vuelve a la vista desde la que se entró', () => {
    history.replaceState(null, '', '/#estudios')
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'SALA' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(location.hash).toBe('#sala')
    expect(tiles()).toHaveLength(9)
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(location.hash).toBe('#estudios')
  })
})
