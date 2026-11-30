/**
 * Energía (#992): sección propia del grupo Mercado, con los inventarios y la producción semanales
 * de la EIA y el globo de rutas de buques. Es el mismo contenido que antes vivía en la pestaña
 * Energía de la Terminal (#882, #903): se reutiliza `TerminalEnergy`, sin duplicar lógica. Sigue con
 * el mismo candado de la Academia que las noticias de la Terminal. Es contexto, no una señal.
 */
import { TerminalEnergy } from '@/components/ui/terminal-energy'
import { ToolLock } from '@/components/ui/tool-lock'

export function EnergyView() {
  return (
    <div data-section="energia" className="grid min-w-0 gap-3">
      <ToolLock tool="tool.terminal_news">
        <TerminalEnergy />
      </ToolLock>
    </div>
  )
}
