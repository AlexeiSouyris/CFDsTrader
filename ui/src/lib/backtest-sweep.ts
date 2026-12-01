/**
 * Barrido de variantes en el gateway (#1028). La UI **solo pide y junta**: el motor arma las
 * variantes, corre cada una con el backtest de siempre y manda cada curva apenas la termina.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/backtest/sweep/options` | `backtest_sweep.v1#/$defs/options` |
 * | `POST /api/v1/backtest/sweep` | `$defs/request` → SSE de `backtest_sweep.v1` |
 * | `POST /api/v1/backtest/sweep/variant` | `$defs/detail_request` → `$defs/detail` |
 *
 * `EventSource` no manda body, así que el SSE se lee del `fetch` (cada `data:` es un mensaje).
 * `applySweep` solo junta los mensajes en el estado; no calcula nada de trading.
 */
import type {
  CurvePoint,
  SweepDetail,
  SweepDetailRequest,
  SweepMessage,
  SweepMetrics,
  SweepOptions,
  SweepRequest,
  SweepSummary,
} from '@/lib/backtest-sweep-contracts'
import { useRemote } from '@/lib/liquidity-api'
import { GatewayError, request } from '@/lib/paper-api'

export const fetchSweepOptions = (signal?: AbortSignal) =>
  request<SweepOptions>('/api/v1/backtest/sweep/options', { signal })

export const useSweepOptions = () => useRemote('backtest-sweep-options', fetchSweepOptions)

export const fetchSweepDetail = (body: SweepDetailRequest, signal?: AbortSignal) =>
  request<SweepDetail>('/api/v1/backtest/sweep/variant', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    signal,
  })

/** Los mensajes de un texto SSE ya completo (bloques separados por una línea en blanco). */
export function parseSse(text: string): SweepMessage[] {
  return text
    .split('\n\n')
    .map((block) =>
      block
        .split('\n')
        .filter((l) => l.startsWith('data: '))
        .map((l) => l.slice(6))
        .join('\n'),
    )
    .filter((d) => d.length > 0)
    .map((d) => JSON.parse(d) as SweepMessage)
}

/** Pide el barrido y llama a `onMessage` con cada mensaje apenas llega. */
export async function streamSweep(
  body: SweepRequest,
  onMessage: (m: SweepMessage) => void,
  signal?: AbortSignal,
): Promise<void> {
  const res = await fetch('/api/v1/backtest/sweep', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream' },
    body: JSON.stringify(body),
    signal,
  })
  if (!res.ok || !res.body) {
    const detail = await res.text().catch(() => '')
    throw new GatewayError(res.status, detail.trim().slice(0, 200))
  }
  const reader = res.body.getReader()
  const decoder = new TextDecoder()
  let buffer = ''
  for (;;) {
    const { value, done } = await reader.read()
    if (done) break
    buffer += decoder.decode(value, { stream: true })
    const cut = buffer.lastIndexOf('\n\n')
    if (cut < 0) continue
    parseSse(buffer.slice(0, cut)).forEach(onMessage)
    buffer = buffer.slice(cut + 2)
  }
  parseSse(buffer).forEach(onMessage)
}

export type RunKey = string
export const runKey = (market: string, variant: number): RunKey => `${market}#${variant}`

type Start = Extract<SweepMessage, { type: 'start' }>
type Market = Extract<SweepMessage, { type: 'market' }>

export type SweepState = {
  start: Start | null
  markets: Record<string, Market>
  marketErrors: Record<string, string>
  curves: Record<RunKey, CurvePoint[]>
  metrics: Record<RunKey, SweepMetrics>
  skipped: Record<RunKey, string>
  /** Corridas en el orden en que terminaron. */
  order: RunKey[]
  summary: SweepSummary | null
  error: string | null
}

export const EMPTY_SWEEP: SweepState = {
  start: null,
  markets: {},
  marketErrors: {},
  curves: {},
  metrics: {},
  skipped: {},
  order: [],
  summary: null,
  error: null,
}

/** Junta un mensaje en el estado (sin mutar el anterior). */
export function applySweep(s: SweepState, m: SweepMessage): SweepState {
  switch (m.type) {
    case 'start':
      return { ...EMPTY_SWEEP, start: m }
    case 'market':
      return { ...s, markets: { ...s.markets, [m.instrument_id]: m } }
    case 'market_error':
      return { ...s, marketErrors: { ...s.marketErrors, [m.instrument_id]: m.message } }
    case 'curve': {
      const k = runKey(m.instrument_id, m.variant)
      return { ...s, curves: { ...s.curves, [k]: [...(s.curves[k] ?? []), ...m.points] } }
    }
    case 'variant': {
      const k = runKey(m.instrument_id, m.variant)
      return { ...s, metrics: { ...s.metrics, [k]: m.metrics }, order: [...s.order, k] }
    }
    case 'variant_skipped': {
      const k = runKey(m.instrument_id, m.variant)
      return { ...s, skipped: { ...s.skipped, [k]: m.reason } }
    }
    case 'done':
      return { ...s, summary: m.summary }
    case 'error':
      return { ...s, error: m.message }
  }
}

/** El puesto de cada corrida según el resumen del motor (1 = mejor), o nada mientras corre. */
export function ranks(s: SweepState): Record<RunKey, number> {
  const out: Record<RunKey, number> = {}
  for (const r of s.summary?.ranking ?? []) out[runKey(r.instrument_id, r.variant)] = r.rank
  return out
}

/** Un estadístico del motor (Sharpe, DSR) con coma decimal, o «—». Solo formato. */
export const stat = (x: number | null, digits = 2) =>
  x === null ? '—' : x.toFixed(digits).replace('.', ',')
