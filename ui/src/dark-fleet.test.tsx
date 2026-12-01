import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import darkFleet from '../e2e/fixtures/dark-fleet.json'
import { DarkFleetPanel } from '@/components/ui/dark-fleet-panel'
import type { GatewayDarkFleet } from '@/lib/ais-contracts'

const DATA = darkFleet as GatewayDarkFleet

describe('Flota oscura: huecos de AIS en zonas de transbordo (#1120)', () => {
  it('lista el hueco con su zona, horas, reaparición y el aviso de incertidumbre', () => {
    const { container } = render(<DarkFleetPanel data={DATA} state="ok" />)
    const table = screen.getByRole('table', { name: /Huecos de AIS/ })
    const row = within(table).getByRole('row', { name: /TEST TANKER/ })
    expect(row).toHaveTextContent('Fujairah / Khor Fakkan')
    expect(row).toHaveTextContent('20,5 h')
    expect(row).toHaveTextContent('dentro de la zona')
    expect(row).toHaveTextContent('24,3 km')
    expect(row).toHaveTextContent('posible almacenamiento flotante')
    expect(container.textContent).toContain('Hueco de AIS ≠ apagado intencional')
  })

  it('sin huecos lo dice con la definición', () => {
    render(<DarkFleetPanel data={{ ...DATA, gaps: [] }} state="ok" />)
    expect(screen.getByRole('status')).toHaveTextContent('12 h o más')
    expect(screen.queryByRole('table')).toBeNull()
  })

  it('sin gateway lo dice y no inventa huecos', () => {
    render(<DarkFleetPanel data={null} state="error" />)
    expect(screen.getByRole('status')).toHaveTextContent('Sin conexión con el gateway')
  })
})
