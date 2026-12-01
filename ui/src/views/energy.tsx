/**
 * Energía (#992): sección propia del grupo Mercado, con los inventarios y la producción semanales
 * de la EIA y el globo de rutas de buques. Es el mismo contenido que antes vivía en la pestaña
 * Energía de la Terminal (#882, #903): se reutiliza `TerminalEnergy`, sin duplicar lógica. Sigue con
 * el mismo candado de la Academia que las noticias de la Terminal. Debajo, los grados-día de NOAA
 * contra la normal con el inventario de destilados (#1131). Es contexto, no una señal.
 */
import { DegreeDaysPanel } from '@/components/ui/degree-days-panel'
import { TerminalEnergy } from '@/components/ui/terminal-energy'
import { ToolLock } from '@/components/ui/tool-lock'

export function EnergyView() {
  return (
    <div data-section="energia" className="grid min-w-0 gap-3">
      <ToolLock tool="tool.terminal_news">
        <TerminalEnergy />
        <div className="mt-6">
          <DegreeDaysPanel />
        </div>
      </ToolLock>
    </div>
  )
}
