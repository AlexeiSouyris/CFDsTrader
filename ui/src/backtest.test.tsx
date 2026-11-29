/**
 * Backtest (#872): apartado propio entre Inicio y Terminal, con las corridas que manda el motor. Las
 * corridas se mudaron de Performance sin duplicarse.
 */
import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import App from '@/App'
import { BACKTEST_RUNS } from '@/mocks'
import { BacktestView } from '@/views/backtest'
import { NAV_SECTIONS, VIEWS } from '@/views/nav'
import { PerformanceView } from '@/views/performance'

afterEach(() => {
  vi.unstubAllGlobals()
  localStorage.clear()
  history.replaceState(null, '', '#')
})

const offline = () =>
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('', { status: 503 })),
  )

describe('Backtest en la navegación (#872)', () => {
  it('va justo después de Inicio y antes de Terminal', () => {
    expect(NAV_SECTIONS.slice(0, 3)).toEqual(['inicio', 'backtest', 'terminal'])
    expect(VIEWS.slice(0, 3).map((v) => v.id)).toEqual(['inicio', 'backtest', 'terminal'])
    expect(VIEWS.find((v) => v.id === 'backtest')?.label).toBe('Backtest')
  })

  it('la barra lateral muestra Inicio, Backtest y Terminal en ese orden, y #backtest la abre', () => {
    offline()
    render(<App initialStage="app" />)
    // la barra lateral (la del celular lleva solo las pestañas principales y "Más")
    const nav = screen.getByRole('navigation', { name: 'Accesos' })
    const labels = within(nav)
      .getAllByRole('link')
      .map((a) => a.textContent ?? '')
    const at = (label: string) => labels.findIndex((t) => t.includes(label))
    expect(at('Inicio')).toBeGreaterThanOrEqual(0)
    expect(at('Backtest')).toBe(at('Inicio') + 1)
    expect(at('Terminal')).toBe(at('Backtest') + 1)

    fireEvent.click(within(nav).getByRole('link', { name: /Backtest/ }))
    expect(location.hash).toBe('#backtest')
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Backtest')
  })
})

describe('la vista Backtest (#872)', () => {
  it('muestra las corridas tal como llegan, marcadas de ejemplo sin gateway, sin prometer nada', async () => {
    offline()
    render(<BacktestView />)
    expect(
      await screen.findByText(`${BACKTEST_RUNS.length} corridas (ejemplo)`),
    ).toBeInTheDocument()
    const rows = within(screen.getByRole('table', { name: 'Corridas de backtest' }))
      .getAllByRole('row')
      .slice(1)
    expect(rows).toHaveLength(BACKTEST_RUNS.length)
    expect(rows[0]).toHaveTextContent(BACKTEST_RUNS[0].run_id)
    expect(screen.getByRole('heading', { name: 'Estadísticas de la última corrida' })).toBeVisible()
    expect(document.body).toHaveTextContent('resultados del pasado')
    expect(document.body).not.toHaveTextContent(/ganancia asegurada|garantizad/i)
  })

  it('Performance ya no tiene la tabla de corridas: enlaza a Backtest', async () => {
    offline()
    const onOpen = vi.fn()
    render(<PerformanceView onOpen={onOpen} />)
    expect(screen.queryByRole('table', { name: 'Corridas de backtest' })).toBeNull()
    expect(screen.queryByRole('heading', { name: 'Estadísticas de la última corrida' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Ver las corridas en Backtest →' }))
    expect(onOpen).toHaveBeenCalledWith('backtest')
  })
})
