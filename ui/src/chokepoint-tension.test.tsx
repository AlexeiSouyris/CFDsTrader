import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import tension from '../e2e/fixtures/chokepoint-tension.json'
import { TensionPanel } from '@/components/ui/chokepoint-tension'
import type { GatewayChokepointTension } from '@/lib/chokepoints-contracts'
import { bandColor, bandLabel } from '@/lib/tension-style'

const DATA = tension as GatewayChokepointTension

const answer = (status: number, body: unknown) =>
  vi.fn(async () =>
    status === 200
      ? new Response(JSON.stringify(body), { status })
      : new Response('error', { status }),
  ) as unknown as typeof fetch

afterEach(() => vi.unstubAllGlobals())

describe('Índice de Tensión de Chokepoints (#1119)', () => {
  it('muestra puntaje, banda, cambio en 24 h, z de cada componente y el aviso', async () => {
    const fetch = answer(200, DATA)
    vi.stubGlobal('fetch', fetch)
    const { container } = render(<TensionPanel />)
    const hormuz = (await screen.findByText('Estrecho de Ormuz')).closest('li')!
    expect(hormuz).toHaveAttribute('data-tension-band', 'alta')
    expect(hormuz).toHaveTextContent('62,5')
    expect(hormuz).toHaveTextContent('+8,1 en 24 h')
    expect(hormuz).toHaveTextContent('Tránsitos z −2,10')
    expect(hormuz).toHaveTextContent('AIS sin dato')
    const bab = screen.getByText('Bab el-Mandeb').closest('li')!
    expect(bab).toHaveTextContent('sin datos')
    expect(bab).not.toHaveTextContent('en 24 h')
    const text = container.textContent ?? ''
    expect(text).toContain('No es una señal ni un pronóstico')
    expect(text).toContain('The GDELT Project')
    expect(fetch).toHaveBeenCalledWith('/api/v1/chokepoints/tension', expect.anything())
  })

  it('sin gateway lo dice y no inventa un índice', async () => {
    vi.stubGlobal('fetch', answer(500, null))
    render(<TensionPanel />)
    expect(await screen.findByRole('status')).toHaveTextContent('Sin conexión con el gateway')
  })

  it('el color sale del lugar de la banda; sin banda conocida, gris', () => {
    expect(bandColor(DATA, 'baja')).toBe('#4fa883')
    expect(bandColor(DATA, 'critica')).toBe('#d2493d')
    expect(bandColor(DATA, 'sin_datos')).toBe('#8b94a3')
    expect(bandColor(null, 'alta')).toBe('#8b94a3')
    expect(bandLabel('critica')).toBe('crítica')
  })
})
