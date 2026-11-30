/**
 * Gráfico de TradingView (#943): la configuración sale de `config/tradingview.toml`, el script es
 * solo el oficial y se pide recién al abrir el panel.
 */
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { beforeEach, describe, expect, it } from 'vitest'

import { TradingViewPanel } from '@/components/ui/tradingview-panel'
import {
  isOfficialScript,
  parseConfig,
  parseTables,
  TRADINGVIEW,
  widgetConfig,
} from '@/lib/tradingview'

const TOML = `
[widget]
script_url = "https://s3.tradingview.com/external-embedding/embed-widget-advanced-chart.js"
locale = "es"
timezone = "Etc/UTC"

[intervals]
"15m" = "15"   # comentario

[symbols]
US100 = "NASDAQ:NDX"
"MNQ.C" = "CME_MINI:MNQ1!"
`

describe('config/tradingview.toml', () => {
  it('lee tablas y claves sueltas o entre comillas', () => {
    expect(parseTables(TOML).symbols).toEqual({
      US100: 'NASDAQ:NDX',
      'MNQ.C': 'CME_MINI:MNQ1!',
    })
  })

  it('rechaza un script que no es de TradingView o no es https', () => {
    expect(isOfficialScript('https://s3.tradingview.com/x.js')).toBe(true)
    expect(isOfficialScript('http://s3.tradingview.com/x.js')).toBe(false)
    expect(isOfficialScript('https://tradingview.com.evil.example/x.js')).toBe(false)
    expect(isOfficialScript('https://evil.example/tradingview.com.js')).toBe(false)
    expect(() => parseConfig(TOML.replace('s3.tradingview.com', 'cdn.example.com'))).toThrow(
      /script_url/,
    )
  })

  it('rechaza un instrumento con símbolo y excluido a la vez', () => {
    expect(() => parseConfig(TOML + '\n[excluded]\nUS100 = "x"\n')).toThrow(/excluido/)
  })

  it('rechaza un símbolo mal formado y una línea que no entiende', () => {
    expect(() => parseConfig(TOML.replace('NASDAQ:NDX', 'NDX'))).toThrow(/US100/)
    expect(() => parseConfig(TOML + '\nfoo = 3\n')).toThrow(/línea/)
  })

  it('el archivo del repo es válido y cubre el catálogo del motor y los de IBKR', () => {
    const catalog = [
      ...readFileSync('../config/instruments.toml', 'utf8').matchAll(/^\[instruments\.(\w+)\]/gm),
    ].map((m) => m[1])
    const ibkr = [...readFileSync('../config/ibkr.toml', 'utf8').matchAll(/^id = "([^"]+)"/gm)].map(
      (m) => m[1],
    )
    expect(catalog.length).toBeGreaterThan(0)
    // cada instrumento tiene su símbolo o el motivo por el que no lo tiene
    for (const id of [...catalog, ...ibkr])
      expect(TRADINGVIEW.symbols[id] ?? TRADINGVIEW.excluded[id], id).toBeDefined()
    for (const id of catalog) expect(TRADINGVIEW.symbols[id], id).toBeDefined()
    expect(isOfficialScript(TRADINGVIEW.scriptUrl)).toBe(true)
    expect(TRADINGVIEW.timezone).toBe('Etc/UTC')
  })

  it('arma el widget con el instrumento fijo, en UTC y con nuestro tema', () => {
    const w = widgetConfig(TRADINGVIEW, 'NASDAQ:NDX', '1h', 'light', { background: '#ffffff' })
    expect(w).toMatchObject({
      symbol: 'NASDAQ:NDX',
      interval: '60',
      timezone: 'Etc/UTC',
      theme: 'light',
      allow_symbol_change: false,
      backgroundColor: '#ffffff',
    })
  })
})

describe('TradingViewPanel', () => {
  beforeEach(() => localStorage.clear())

  it('cerrado no pide nada a TradingView; al abrir monta el script oficial', async () => {
    const { container } = render(
      <div data-theme="light">
        <TradingViewPanel instrument="US100" timeframe="15m" />
      </div>,
    )
    expect(container.querySelector('script')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Ver en TradingView' }))
    const script = await waitFor(() => {
      const el = container.querySelector('script')
      if (!el) throw new Error('sin script')
      return el
    })
    expect(container.querySelectorAll('script')).toHaveLength(1)
    expect(script.src).toBe(TRADINGVIEW.scriptUrl)
    const cfg = JSON.parse(script.textContent!)
    expect(cfg).toMatchObject({ symbol: 'OANDA:NAS100USD', interval: '15', theme: 'light' })
    expect(screen.getByRole('link', { name: 'Gráfico de TradingView' })).toHaveAttribute(
      'href',
      'https://www.tradingview.com/',
    )
    expect(localStorage.getItem('cfds.tradingview.open')).toBe('1')
  })

  it('sin símbolo en la config, lo dice y no monta el widget', async () => {
    const { container } = render(<TradingViewPanel instrument="ZZZ" timeframe="15m" />)
    fireEvent.click(screen.getByRole('button', { name: 'Ver en TradingView' }))
    await Promise.resolve()
    expect(container.querySelector('script')).toBeNull()
    expect(screen.getByText(/ZZZ: sin gráfico de TradingView/)).toBeInTheDocument()
  })

  it('un instrumento excluido muestra el motivo de la config', () => {
    render(<TradingViewPanel instrument="MNQ" timeframe="15m" />)
    expect(
      screen.getByText(/MNQ: sin gráfico de TradingView \(el widget gratuito/),
    ).toBeInTheDocument()
  })

  it('sigue al tema de la app', async () => {
    localStorage.setItem('cfds.tradingview.open', '1')
    const { container } = render(
      <div data-theme="dark">
        <TradingViewPanel instrument="QQQ" timeframe="1m" />
      </div>,
    )
    const theme = () => JSON.parse(container.querySelector('script')?.textContent ?? '{}').theme
    await waitFor(() => expect(theme()).toBe('dark'))
    container.firstElementChild!.setAttribute('data-theme', 'light')
    await waitFor(() => expect(theme()).toBe('light'))
    expect(container.querySelectorAll('script')).toHaveLength(1)
  })
})
