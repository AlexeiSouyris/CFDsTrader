/**
 * Línea de tiempo de eventos sobre el gráfico (#1034): lectura del gateway, qué tipos se ven
 * (guardado en el navegador) y en qué vela va cada evento. Solo presentación: los eventos, su
 * hora de publicación, la sorpresa y el movimiento llegan del motor (`gateway_chart_events.v1`).
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/chart/events?instrument&timeframe&source&from&to` | `gateway_chart_events.v1` |
 */
import { useEffect, useState } from 'react'

import type { ChartEvent, ChartEventKind, GatewayChartEvents } from '@/lib/chart-events-contracts'
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

/** Cada tipo: su nombre, su letra en el gráfico y la vista que lo amplía (`#hash`). */
export const EVENT_KINDS: readonly {
  id: ChartEventKind
  label: string
  glyph: string
  view: { hash: string; label: string }
}[] = [
  {
    id: 'fomc_statement',
    label: 'Comunicados del FOMC',
    glyph: 'F',
    view: { hash: 'noticias', label: 'Ver en Noticias' },
  },
  {
    id: 'macro_release',
    label: 'Datos del calendario',
    glyph: 'C',
    view: { hash: 'noticias', label: 'Ver el calendario en Noticias' },
  },
  {
    id: 'eia_release',
    label: 'Informes de la EIA',
    glyph: 'E',
    view: { hash: 'energia', label: 'Ver en Energía' },
  },
  {
    id: 'gdelt_spike',
    label: 'Picos de GDELT',
    glyph: 'G',
    view: { hash: 'energia', label: 'Ver el globo en Energía' },
  },
  {
    id: 'central_bank_news',
    label: 'Noticias de la Fed y el BCE',
    glyph: 'N',
    view: { hash: 'noticias', label: 'Ver en Noticias' },
  },
  {
    id: 'tradingview_alert',
    label: 'Alertas de TradingView',
    glyph: 'A',
    view: { hash: 'terminal', label: 'Ver en la Terminal' },
  },
]

export const kindInfo = (id: ChartEventKind) => EVENT_KINDS.find((k) => k.id === id)!

export type EventKindState = Record<ChartEventKind, boolean>

const KINDS_KEY = 'cfdstrader:chart-events'
const KINDS_EVENT = 'cfdstrader:chart-events'

/** Por defecto se ven todos. */
const DEFAULT_KINDS = Object.fromEntries(EVENT_KINDS.map((k) => [k.id, true])) as EventKindState

export function loadKinds(): EventKindState {
  try {
    const raw = JSON.parse(localStorage.getItem(KINDS_KEY) ?? 'null') as unknown
    if (!raw || typeof raw !== 'object') return { ...DEFAULT_KINDS }
    const saved = raw as Record<string, unknown>
    const out = { ...DEFAULT_KINDS }
    for (const k of EVENT_KINDS)
      if (typeof saved[k.id] === 'boolean') out[k.id] = saved[k.id] as boolean
    return out
  } catch {
    return { ...DEFAULT_KINDS }
  }
}

export function saveKinds(state: EventKindState) {
  try {
    localStorage.setItem(KINDS_KEY, JSON.stringify(state))
  } catch {
    // modo privado o almacenamiento bloqueado: se ve igual, solo no se recuerda
  }
}

/** Qué tipos se ven, compartido por todos los gráficos de la página y guardado en el navegador. */
export function useEventKinds(): [EventKindState, (id: ChartEventKind, on: boolean) => void] {
  const [kinds, setKinds] = useState<EventKindState>(loadKinds)
  useEffect(() => {
    const sync = () => setKinds(loadKinds())
    window.addEventListener(KINDS_EVENT, sync)
    return () => window.removeEventListener(KINDS_EVENT, sync)
  }, [])
  const toggle = (id: ChartEventKind, on: boolean) => {
    const next = { ...loadKinds(), [id]: on }
    saveKinds(next)
    setKinds(next)
    window.dispatchEvent(new Event(KINDS_EVENT))
  }
  return [kinds, toggle]
}

/** Lo que se pide: el instrumento, el timeframe y la fuente del gráfico, y su tramo de velas. */
export type ChartEventsQuery = {
  instrument: string
  timeframe: '15m' | '1h' | '1d'
  source: 'ig' | 'futures' | 'ibkr'
  from: string
  to: string
}

/** El tramo más largo que acepta el gateway (`[chart_events] max_days`). */
const MAX_DAYS = 120
const DAY_MS = 86_400_000

export function chartEventsUrl(q: ChartEventsQuery): string {
  const to = Date.parse(q.to)
  const from = Math.max(Date.parse(q.from), to - MAX_DAYS * DAY_MS)
  const p = new URLSearchParams({
    instrument: q.instrument,
    timeframe: q.timeframe,
    source: q.source,
    from: new Date(from).toISOString(),
    to: new Date(to).toISOString(),
  })
  return `/api/v1/chart/events?${p.toString()}`
}

async function getJson<T>(url: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(url, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as T
}

/** Los eventos del tramo; `null` = no pedir (sin velas o un timeframe que el motor no mide). */
export function useChartEvents(q: ChartEventsQuery | null) {
  const url = q ? chartEventsUrl(q) : null
  return useRemote(url, (signal) => getJson<GatewayChartEvents>(url ?? '', signal), REFRESH_MS)
}

/** Un grupo de eventos que caen en la misma vela. */
export type EventGroup = { index: number; events: ChartEvent[] }

/**
 * En qué vela va cada evento: la que estaba abierta cuando se publicó (la primera cuyo cierre es
 * posterior a `available_at`). Uno publicado justo al cierre de una vela va en la siguiente, que
 * es donde el precio pudo reaccionar; uno con el mercado cerrado, en la vela que abre después.
 * Los que caen antes de la primera vela cargada o después de la última no se dibujan.
 */
export function groupByBar(
  events: readonly ChartEvent[],
  starts: readonly number[],
  ends: readonly number[],
  kinds: EventKindState,
): EventGroup[] {
  const byIndex = new Map<number, ChartEvent[]>()
  for (const e of events) {
    if (!kinds[e.kind]) continue
    const t = Date.parse(e.available_at)
    if (!Number.isFinite(t)) continue
    let lo = 0
    let hi = ends.length
    while (lo < hi) {
      const mid = (lo + hi) >> 1
      if (ends[mid] <= t) lo = mid + 1
      else hi = mid
    }
    if (lo >= ends.length) continue
    // antes de la primera vela cargada: no se dibuja (con el mercado cerrado, va en la que abre)
    if (lo === 0 && t < starts[0]) continue
    const list = byIndex.get(lo) ?? []
    list.push(e)
    byIndex.set(lo, list)
  }
  return [...byIndex.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([index, evs]) => ({ index, events: evs }))
}
