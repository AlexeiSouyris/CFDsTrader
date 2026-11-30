/**
 * El reproductor del backtest visual (#965): qué se ve en el cursor y cómo se mueve. **No calcula
 * nada de trading** (CLAUDE.md §1): solo recorta lo que mandó el motor (`backtest_replay.v1`) hasta
 * la vela del cursor, nunca una posterior. El stop y el objetivo de la operación abierta son los
 * que el motor puso con su vela; el capital, el que el motor dio para esa vela.
 *
 * Con `prefers-reduced-motion` no hay reproducción automática: se avanza de a una vela o de
 * operación en operación (modo paso a paso).
 */
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react'

import type { BacktestReplay, ReplayEvent, ReplayTrade } from '@/lib/backtest-replay-contracts'

/** Velas por segundo de cada velocidad. */
export const SPEEDS = [2, 8, 32, 128] as const
export type Speed = (typeof SPEEDS)[number]

/** El cursor dentro de `[0, total − 1]`. */
export const clamp = (cursor: number, total: number) =>
  Math.max(0, Math.min(total - 1, Math.round(cursor)))

/** La vela de la señal de la próxima operación después del cursor, o `null`. */
export function nextTrade(trades: readonly ReplayTrade[], cursor: number): number | null {
  return trades.find((t) => t.signal_index > cursor)?.signal_index ?? null
}

/** La vela de la señal de la operación anterior al cursor, o `null`. */
export function prevTrade(trades: readonly ReplayTrade[], cursor: number): number | null {
  return trades.findLast((t) => t.signal_index < cursor)?.signal_index ?? null
}

/** La operación abierta en la vela `cursor` (entró y todavía no salió), con el stop vigente. */
export type OpenTrade = { trade: ReplayTrade; stop: string }

/** Lo que se ve en la vela `cursor`: nada posterior. */
export type Frame = {
  cursor: number
  candles: BacktestReplay['candles']
  lines: { id: string; label: string; values: (string | null)[] }[]
  bands: BacktestReplay['bands']
  events: ReplayEvent[]
  open: OpenTrade | null
  /** operaciones ya cerradas (su última salida en la vela del cursor o antes) */
  closed: ReplayTrade[]
  equity: string[]
}

export function frame(data: BacktestReplay, at: number): Frame {
  const cursor = clamp(at, data.candles.length)
  const upTo = cursor + 1
  const trade = data.trades.find((t) => t.entry_index <= cursor && cursor < t.close_index)
  const stop = trade?.stops.filter((s) => s.index <= cursor).at(-1)
  return {
    cursor,
    candles: data.candles.slice(0, upTo),
    lines: data.lines.map((l) => ({ ...l, values: l.values.slice(0, upTo) })),
    bands: data.bands.map((b) => ({ ...b, values: b.values.slice(0, upTo) })),
    events: data.events.filter((e) => e.index <= cursor),
    open: trade && stop ? { trade, stop: stop.price } : null,
    closed: data.trades.filter((t) => t.close_index <= cursor),
    equity: data.equity.slice(0, upTo),
  }
}

const REDUCED = '(prefers-reduced-motion: reduce)'
const media = () =>
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia(REDUCED)
    : null

function subscribe(onChange: () => void) {
  const m = media()
  m?.addEventListener?.('change', onChange)
  return () => m?.removeEventListener?.('change', onChange)
}

/** ¿La persona pidió menos movimiento? Sigue los cambios. */
export function useReducedMotion(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => media()?.matches === true,
    () => false,
  )
}

/**
 * El estado del reproductor de `total` velas: cursor, reproducción y velocidad. Con movimiento
 * reducido, `play` no hace nada (`canPlay` = false). Al llegar a la última vela se pausa solo.
 */
export function usePlayer(total: number) {
  const reduced = useReducedMotion()
  const [cursor, setCursor] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [speed, setSpeed] = useState<Speed>(SPEEDS[1])
  const running = playing && !reduced && cursor < total - 1
  useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => setCursor((c) => clamp(c + 1, total)), 1000 / speed)
    return () => window.clearInterval(id)
  }, [running, speed, total])
  const go = useCallback((to: number) => setCursor(clamp(to, total)), [total])
  return {
    cursor: clamp(cursor, total),
    playing: running,
    speed,
    canPlay: !reduced,
    setSpeed,
    play: () => {
      if (reduced) return
      if (cursor >= total - 1) setCursor(0)
      setPlaying(true)
    },
    pause: () => setPlaying(false),
    step: (n: number) => {
      setPlaying(false)
      go(cursor + n)
    },
    go: (to: number) => {
      setPlaying(false)
      go(to)
    },
  }
}
