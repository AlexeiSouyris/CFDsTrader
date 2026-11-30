/**
 * Lo común de los interactivos de las lecciones 11.5 y 11.7 (#967): pedir un día al motor
 * (`academy_session_flow.v1`) y dónde arranca la sesión. Sin cálculos de trading.
 */
import { useState } from 'react'

import { fetchSessionFlow, type SessionFlowDay } from '@/lib/widget-session-flow-api'

import { useEngine } from './use-engine'

export const btn =
  'inline-flex min-h-9 items-center gap-1.5 rounded-sm border border-border px-3 text-[12.5px] font-semibold transition-colors hover:bg-surface disabled:opacity-50'

/** Pide un día al motor; «Otro día» cambia la semilla. */
export function useSessionDay() {
  const [instrument, setInstrument] = useState<string | null>(null)
  const [draw, setDraw] = useState(0)
  const state = useEngine(`${instrument ?? ''}|${draw}`, (signal) =>
    fetchSessionFlow({ instrument_id: instrument, seed: null }, signal),
  )
  return {
    state,
    pick: (id: string) => setInstrument(id),
    redraw: () => setDraw((d) => d + 1),
  }
}

/** La primera vela de la sesión del día (donde arranca el replay). */
export const openIndex = (d: SessionFlowDay) =>
  Math.max(
    0,
    d.candles.findIndex((c) => c.start >= d.open),
  )
