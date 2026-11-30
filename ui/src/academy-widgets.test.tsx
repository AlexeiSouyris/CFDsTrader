/**
 * Widgets «Interactivo» de las lecciones (#925): mandan al motor lo que se escribe y muestran lo que
 * vuelve, sin hacer cuentas. Las respuestas son de prueba con la forma de los contratos.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { LESSON_WIDGETS } from '@/components/ui/lesson-widgets'
import { LosingStreak } from '@/components/academy-widgets/losing-streak'
import { RConverter } from '@/components/academy-widgets/r-converter'
import { ENGINE_DEBOUNCE_MS } from '@/components/academy-widgets/use-engine'
import type { RMeasures, Streak } from '@/lib/academy-tools'

const ok = (body: unknown) => Promise.resolve(new Response(JSON.stringify(body), { status: 200 }))

const R: RMeasures = {
  size_per_point: '2',
  stop_points: '40',
  one_r: '80',
  points: '-40',
  money: '-80',
  r: '-1',
}

const step = (n: number, kill = false) => ({
  n,
  equity_before: '10000',
  drawdown_pct: '0',
  factor: '1',
  risk_pct: '1',
  risk_money: '100',
  equity_after: '9900',
  drawdown_after_pct: '1',
  kill_switch: kill,
})

const STREAK: Streak = {
  equity: '10000',
  risk_per_trade_pct: '1',
  max_drawdown_pct: '15',
  max_daily_loss_pct: '3',
  kill_switch_equity: '8500',
  steps: [step(1), step(2), step(3, true)],
}

let fetchMock: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.useFakeTimers()
  fetchMock = vi.fn()
  vi.stubGlobal('fetch', fetchMock)
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function settle() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ENGINE_DEBOUNCE_MS + 10)
  })
}

describe('registro', () => {
  it('7.1 y 7.4 tienen widget', () => {
    expect(Object.keys(LESSON_WIDGETS)).toEqual(expect.arrayContaining(['7.1', '7.4']))
  })
})

describe('conversor R (7.1)', () => {
  it('manda el resultado con signo y muestra lo que calcula el motor', async () => {
    fetchMock.mockImplementation(() => ok(R))
    render(<RConverter />)
    fireEvent.change(screen.getByLabelText('Resultado'), { target: { value: '−40' } })
    await settle()
    const url = String(fetchMock.mock.calls.at(-1)![0])
    expect(url).toBe('/api/v1/academy/tools/r?size=2&stop=40&points=-40')
    expect(screen.getByText('−1 R')).toBeTruthy()
    expect(screen.getByText('80,00 €')).toBeTruthy()
  })

  it('en € pide money, y sin datos válidos no pide nada', async () => {
    fetchMock.mockImplementation(() => ok(R))
    render(<RConverter />)
    fireEvent.click(screen.getByRole('button', { name: 'En €' }))
    fireEvent.change(screen.getByLabelText('Resultado'), { target: { value: '200' } })
    await settle()
    expect(String(fetchMock.mock.calls.at(-1)![0])).toContain('money=200')
    fetchMock.mockClear()
    fireEvent.change(screen.getByLabelText('Tamaño (€ por punto)'), { target: { value: '0' } })
    await settle()
    expect(fetchMock).not.toHaveBeenCalled()
    expect(screen.getByText(/mayores que cero/)).toBeTruthy()
  })

  it('si el motor falla lo dice y no muestra números', async () => {
    fetchMock.mockImplementation(() => Promise.resolve(new Response('x', { status: 500 })))
    render(<RConverter />)
    await settle()
    expect(screen.getByRole('alert').textContent).toMatch(/El motor no respondió/)
  })
})

describe('mala racha (7.4)', () => {
  it('muestra los pasos de a uno hasta el kill switch', async () => {
    fetchMock.mockImplementation(() => ok(STREAK))
    render(<LosingStreak />)
    await settle()
    expect(String(fetchMock.mock.calls[0]![0])).toBe('/api/v1/academy/tools/streak?equity=10000')
    expect(screen.getAllByRole('row')).toHaveLength(2)
    fireEvent.click(screen.getByRole('button', { name: 'Otra pérdida' }))
    expect(screen.getAllByRole('row')).toHaveLength(3)
    fireEvent.click(screen.getByRole('button', { name: 'Hasta el kill switch' }))
    expect(screen.getAllByRole('row')).toHaveLength(4)
    expect(screen.getByText(/Salta el kill switch/)).toBeTruthy()
    expect(
      (screen.getByRole('button', { name: 'Otra pérdida' }) as HTMLButtonElement).disabled,
    ).toBe(true)
    fireEvent.click(screen.getByRole('button', { name: 'Empezar de nuevo' }))
    expect(screen.getAllByRole('row')).toHaveLength(2)
  })
})
