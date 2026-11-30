/** Piezas comunes de los widgets de lección (#925): campos, estado del pedido y nota al pie. */
import type { ReactNode } from 'react'

import type { EngineState } from './use-engine'

export const field =
  'mt-1 block min-h-10 w-full min-w-0 rounded-sm border border-border bg-surface px-2.5 py-1.5 text-[13px] tabular-nums outline-none transition-colors hover:border-foreground/30 focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/40'
export const label =
  'block min-w-0 text-[11px] font-bold tracking-[0.06em] text-muted-foreground uppercase'

/** Lo que se ve mientras el motor no respondió, o si falló. `null` si ya hay datos. */
export function EngineStatus<T>({ state, idle }: { state: EngineState<T>; idle: string }) {
  if (state.status === 'ok') return null
  if (state.status === 'error')
    return (
      <p role="alert" className="text-[12.5px] text-down">
        {`El motor no respondió (${state.message}). Sin el motor no se muestra ningún número.`}
      </p>
    )
  return (
    <p role="status" className="text-[12.5px] text-muted-foreground">
      {state.status === 'idle' ? idle : 'Calculando en el motor…'}
    </p>
  )
}

export function Footnote({ children }: { children: ReactNode }) {
  return <p className="text-[11.5px] leading-relaxed text-muted-foreground">{children}</p>
}
