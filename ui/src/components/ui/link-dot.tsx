/**
 * El punto del grupo de enlace (#1073) de un gráfico o panel: cada toque pasa al color siguiente
 * (ninguno → rojo → verde → azul → amarillo → ninguno). Al sumarse a un color que ya tiene
 * instrumento, el panel lo toma (`onJoin`).
 */
import {
  LINK_HEX,
  LINK_LABEL,
  nextLinkColor,
  setLinkColor,
  useLinkColors,
  type LinkedInstrument,
} from '@/lib/link-groups'
import { cn } from '@/lib/utils'

export function LinkDot({
  panel,
  label,
  onJoin,
  className,
}: {
  /** el id del panel (por ejemplo `multigrafico:2`) */
  panel: string
  /** qué panel es, para el lector de pantalla */
  label: string
  onJoin?: (i: LinkedInstrument) => void
  className?: string
}) {
  const color = useLinkColors()[panel] ?? null
  const now = color ? LINK_LABEL[color] : 'sin grupo'
  const next = nextLinkColor(color)
  return (
    <button
      type="button"
      data-link-dot={color ?? 'none'}
      aria-label={`Grupo de enlace de ${label}: ${now}. Cambiar a ${next ? LINK_LABEL[next] : 'sin grupo'}`}
      title={`Grupo de enlace: ${now}. Los paneles del mismo color siguen el mismo instrumento.`}
      onClick={(e) => {
        e.stopPropagation()
        const joined = setLinkColor(panel, next)
        if (joined) onJoin?.(joined)
      }}
      className={cn(
        'grid size-6 shrink-0 place-items-center rounded-sm transition-colors hover:bg-surface focus-visible:outline-2 focus-visible:outline-ring',
        className,
      )}
    >
      <span
        aria-hidden
        className={cn('size-2.5 rounded-full', !color && 'border border-muted-foreground/60')}
        style={color ? { background: LINK_HEX[color] } : undefined}
      />
    </button>
  )
}
