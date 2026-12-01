import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'

import App from '@/App'
import { findCode, FUNCTION_CODES, parseCode } from '@/lib/function-codes'
import {
  clearFocusedChart,
  clearFocusedChokepoint,
  focusedChart,
  focusedChokepoint,
} from '@/lib/terminal-focus'

const CATALOG = ['US100', 'DE40', 'US500']

describe('códigos de función (#1075)', () => {
  afterEach(() => {
    localStorage.clear()
    clearFocusedChart()
    clearFocusedChokepoint()
    history.replaceState(null, '', '/')
  })

  it('cada código es único, en mayúsculas y con su ayuda', () => {
    const codes = FUNCTION_CODES.map((c) => c.code)
    expect(new Set(codes).size).toBe(codes.length)
    for (const c of FUNCTION_CODES) {
      expect(c.code).toBe(c.code.toUpperCase())
      expect(c.help.length).toBeGreaterThan(10)
    }
    expect(codes).toEqual(
      expect.arrayContaining(['GP', 'ECO', 'ORMUZ', 'SUEZ', 'MALACA', 'BAB', 'COT', 'EST']),
    )
    expect(codes).toEqual(expect.arrayContaining(['CRISIS', 'YSI', 'SALA', 'BT', 'AYUDA']))
  })

  it('lee `<INSTRUMENTO> GP` y `GP <INSTRUMENTO>`, sin importar mayúsculas', () => {
    expect(parseCode('us100 gp', CATALOG)?.action).toEqual({ kind: 'chart', instrument: 'US100' })
    expect(parseCode('GP DE40', CATALOG)?.action).toEqual({ kind: 'chart', instrument: 'DE40' })
    // un instrumento que no está en el catálogo no es un código
    expect(parseCode('XX99 GP', CATALOG)).toBeNull()
    // sin catálogo (sin gateway) se acepta el nombre
    expect(parseCode('XX99 GP', [])?.action).toEqual({ kind: 'chart', instrument: 'XX99' })
    // GP solo necesita el instrumento
    expect(parseCode('GP', CATALOG)).toBeNull()
  })

  it('lee los códigos sin argumento y los de argumento opcional', () => {
    expect(parseCode(' eco ', CATALOG)?.action).toEqual({ kind: 'calendar' })
    expect(parseCode('ORMUZ', CATALOG)?.action).toMatchObject({
      kind: 'chokepoint',
      id: 'chokepoint6',
    })
    expect(parseCode('bab', CATALOG)?.action).toMatchObject({ id: 'chokepoint4' })
    expect(parseCode('COT', CATALOG)?.action).toEqual({ kind: 'cot', instrument: null })
    expect(parseCode('COT us500', CATALOG)?.action).toEqual({ kind: 'cot', instrument: 'US500' })
    expect(parseCode('SALA', CATALOG)?.action).toEqual({ kind: 'view', view: 'sala' })
    expect(parseCode('BT', CATALOG)?.action).toEqual({ kind: 'sweep' })
    expect(parseCode('AYUDA gp', CATALOG)?.action).toEqual({ kind: 'help', code: 'GP' })
    expect(parseCode('AYUDA nada', CATALOG)).toBeNull()
    expect(parseCode('ECO US100', CATALOG)).toBeNull()
    expect(parseCode('hola', CATALOG)).toBeNull()
    expect(parseCode('', CATALOG)).toBeNull()
    expect(parseCode('a b c', CATALOG)).toBeNull()
    expect(findCode('suez')?.title).toMatch(/Suez/)
  })

  it('en la paleta, `US100 GP` abre Gráficos con ese instrumento', () => {
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'US100 GP' } })
    expect(screen.getAllByRole('option')[0]).toHaveTextContent(/US100 GP/)
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(location.hash).toBe('#graficos')
  })

  it('en la paleta, `EST` abre Estudios y `AYUDA GP` explica el código', () => {
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'AYUDA GP' } })
    expect(screen.getAllByRole('option')[0]).toHaveTextContent(/Abre Gráficos con ese instrumento/)
    fireEvent.change(input, { target: { value: 'EST' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(location.hash).toBe('#estudios')
  })

  it('`ORMUZ` abre Energía con el globo centrado en el estrecho (#1114)', async () => {
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'ORMUZ' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(location.hash).toBe('#energia')
    await waitFor(() =>
      expect(document.querySelector('[data-ais-globe]')).toHaveAttribute(
        'data-center',
        '56.4,26.6',
      ),
    )
    expect(focusedChokepoint()).toBeNull()
  })

  it('`GP DE40` abre Gráficos con DE40', () => {
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'GP DE40' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    expect(location.hash).toBe('#graficos')
    expect(document.querySelector('[data-chart-slot="0"]')).toHaveAttribute(
      'aria-label',
      expect.stringMatching(/DE40/),
    )
    expect(focusedChart()).toBeNull()
  })

  it('`AYUDA` lista los códigos y elegir GP deja escrito el código para completarlo', () => {
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const input = screen.getByRole('combobox', { name: 'Buscar' })
    fireEvent.change(input, { target: { value: 'ayuda' } })
    const opts = screen.getAllByRole('option').map((o) => o.textContent ?? '')
    expect(opts.some((t) => t.includes('ECO · Calendario económico'))).toBe(true)
    expect(opts.some((t) => t.includes('<INSTRUMENTO> GP'))).toBe(true)
    fireEvent.click(screen.getByRole('option', { name: /<INSTRUMENTO> GP/ }))
    expect(input).toHaveValue('GP ')
  })
})
