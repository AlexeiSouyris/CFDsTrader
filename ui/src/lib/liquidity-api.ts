/**
 * Lectura de la vista de liquidez desde el gateway del motor (#231):
 * - `GET /api/v1/instruments` (`contracts/gateway_instruments.v1`): instrumentos del catálogo,
 *   timeframes y lo que se abre primero;
 * - `GET /api/v1/liquidity?instrument=<id>&timeframe=<tf>[&source=futures][&before=<UTC>]`
 *   (`contracts/liquidity_view.v1`). Sin `source`, las velas del CFD de IG; con `auto` (#628), IG
 *   o, si IG no tiene velas, la fuente de reemplazo que diga el motor.
 * La UI solo pide y muestra; no calcula nada. En desarrollo, Vite manda `/api` al gateway.
 */
import { useEffect, useState } from 'react'

import type { ChartAnalysis } from '@/lib/analysis-contracts'
import { chartBars, type ChartBar } from '@/lib/liquidity-bars'
import type {
  GatewayInstruments,
  LiquidityViewData,
  SessionVwap,
  SourceChoice,
  ViewSource,
  ViewTimeframe,
} from '@/lib/liquidity-contracts'

/** Cada cuánto se vuelve a pedir la vista. Con velas de 15 minutos o más, un minuto alcanza. */
export const REFRESH_MS = 60_000

async function getJson<T>(url: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(url, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as T
}

export const fetchInstruments = (signal?: AbortSignal) =>
  getJson<GatewayInstruments>('/api/v1/instruments', signal)

export const fetchLiquidityView = (
  instrument: string,
  timeframe: ViewTimeframe,
  signal?: AbortSignal,
  source: SourceChoice = 'ig',
  /** la vista tal como se conocía en ese momento (UTC): velas más viejas (#401) */
  before?: string,
) =>
  getJson<LiquidityViewData>(
    `/api/v1/liquidity?instrument=${encodeURIComponent(instrument)}&timeframe=${timeframe}` +
      (source === 'ig' ? '' : `&source=${source}`) +
      (before ? `&before=${encodeURIComponent(before)}` : ''),
    signal,
  )

/** Una página de velas más viejas con su bloque `analysis` (índices de `bars`), si lo trae. */
export type OlderPage = { bars: ChartBar[]; analysis?: ChartAnalysis; vwap?: SessionVwap }

/**
 * Velas cerradas antes de `before` (#401), para el gráfico que se desplaza al pasado, con las
 * herramientas de análisis del motor para esas velas (#511).
 */
export const fetchOlderBars = (
  instrument: string,
  timeframe: ViewTimeframe,
  before: string,
  source: ViewSource['id'] = 'ig',
): Promise<OlderPage> =>
  fetchLiquidityView(instrument, timeframe, undefined, source, before).then((data) => ({
    bars: chartBars(data),
    analysis: data.analysis,
    vwap: data.vwap,
  }))

export type Remote<T> =
  { status: 'loading' } | { status: 'error'; message: string } | { status: 'ok'; data: T }

/**
 * Pedidos compartidos (#886): varios componentes que piden la misma `key` a la vez comparten un
 * solo pedido al gateway, y una respuesta de hace menos de `SHARE_MS` se reusa en vez de volver a
 * pedirla (por ejemplo, el catálogo que leen cuatro paneles de la Terminal). Es solo una caché de
 * lo que respondió el gateway: no calcula nada.
 */
export const SHARE_MS = 2_000
/** Lo último que llegó se muestra enseguida al volver a una vista, si tiene menos de esto. */
export const SHOW_CACHED_MS = 30_000

type Entry = {
  at: number
  data?: unknown
  pending?: Promise<unknown>
  ctrl?: AbortController
  waiting: number
}
const shared = new Map<string, Entry>()

/** Vacía la caché compartida (los tests, entre caso y caso). */
export const clearRemoteCache = () => {
  for (const e of shared.values()) e.ctrl?.abort()
  shared.clear()
}

const cachedValue = <T>(key: string | null): Remote<T> | null => {
  const e = key === null ? undefined : shared.get(key)
  return e && 'data' in e && Date.now() - e.at < SHOW_CACHED_MS
    ? { status: 'ok', data: e.data as T }
    : null
}

/**
 * El pedido de `key`: el que ya está en vuelo, lo que llegó hace menos de `SHARE_MS` o uno nuevo
 * (con `fresh`, siempre uno nuevo). El pedido compartido se cancela solo si nadie lo espera más.
 */
function sharedLoad<T>(
  key: string,
  load: (signal: AbortSignal) => Promise<T>,
  signal: AbortSignal,
  fresh: boolean,
): Promise<T> {
  let e = shared.get(key)
  if (!fresh && e?.pending === undefined && e && 'data' in e && Date.now() - e.at < SHARE_MS)
    return Promise.resolve(e.data as T)
  if (fresh || !e?.pending) {
    e?.ctrl?.abort()
    const ctrl = new AbortController()
    const entry: Entry = { at: e?.at ?? 0, data: e?.data, waiting: 0, ctrl }
    if (!(e && 'data' in e)) delete entry.data
    entry.pending = load(ctrl.signal).then(
      (data) => {
        if (shared.get(key) === entry) {
          entry.data = data
          entry.at = Date.now()
          entry.pending = undefined
          entry.ctrl = undefined
        }
        return data
      },
      (err: unknown) => {
        if (shared.get(key) === entry) {
          entry.pending = undefined
          entry.ctrl = undefined
        }
        throw err
      },
    )
    shared.set(key, entry)
    e = entry
  }
  const entry = e
  const pending = entry.pending as Promise<T>
  entry.waiting += 1
  return new Promise<T>((resolve, reject) => {
    let done = false
    const leave = () => {
      if (done) return
      done = true
      entry.waiting -= 1
      // se cancela en la vuelta siguiente: si otro componente (o el mismo, al volver a montarse)
      // lo pide enseguida, se suma a este pedido en vez de empezar otro
      setTimeout(() => {
        if (entry.waiting === 0 && entry.pending === pending) {
          entry.ctrl?.abort()
          entry.pending = undefined
          entry.ctrl = undefined
        }
      }, 0)
    }
    const onAbort = () => {
      leave()
      reject(new DOMException('cancelado', 'AbortError'))
    }
    if (signal.aborted) return onAbort()
    signal.addEventListener('abort', onAbort, { once: true })
    pending.then(
      (data) => {
        signal.removeEventListener('abort', onAbort)
        if (done) return
        done = true
        entry.waiting -= 1
        resolve(data)
      },
      (err: unknown) => {
        signal.removeEventListener('abort', onAbort)
        if (done) return
        done = true
        entry.waiting -= 1
        reject(err)
      },
    )
  })
}

const pageHidden = () => typeof document !== 'undefined' && document.visibilityState === 'hidden'

/**
 * Pide `load` al montar y, si `every` está, cada `every` ms; con la pestaña del navegador oculta no
 * sondea, y al volver pide enseguida. Un error no borra lo último que llegó. Cambiar `key` vuelve a
 * empezar; cambiar `nonce` vuelve a pedir sin borrar lo que hay. La misma `key` se comparte entre
 * componentes (#886): un pedido en vuelo, una respuesta de hace menos de `SHARE_MS` y, al volver a
 * la vista, lo último que llegó (si tiene menos de `SHOW_CACHED_MS`) mientras se vuelve a pedir.
 */
export function useRemote<T>(
  key: string | null,
  load: (signal: AbortSignal) => Promise<T>,
  every?: number,
  nonce = 0,
): Remote<T> {
  const [state, setState] = useState<{ key: string | null; value: Remote<T> }>(() => ({
    key,
    value: cachedValue<T>(key) ?? { status: 'loading' },
  }))
  const [firstNonce] = useState(nonce)
  useEffect(() => {
    if (key === null) return
    let ctrl = new AbortController()
    const run = (fresh: boolean) => {
      ctrl.abort()
      ctrl = new AbortController()
      const signal = ctrl.signal
      sharedLoad(key, load, signal, fresh).then(
        (data) => {
          if (!signal.aborted) setState({ key, value: { status: 'ok', data } })
        },
        (e: unknown) => {
          if (signal.aborted) return
          const message = e instanceof Error ? e.message : String(e)
          setState((prev) =>
            prev.key === key && prev.value.status === 'ok'
              ? prev
              : { key, value: { status: 'error', message } },
          )
        },
      )
    }
    // un `nonce` nuevo pide sí o sí al gateway; el primero puede usar lo compartido
    run(nonce !== firstNonce)
    const timer = every
      ? window.setInterval(() => {
          if (!pageHidden()) run(false)
        }, every)
      : undefined
    const onVisible = () => {
      if (every && !pageHidden()) run(false)
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', onVisible)
      ctrl.abort()
    }
    // `load` depende solo de `key`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, every, nonce])
  if (state.key === key) return state.value
  return cachedValue<T>(key) ?? { status: 'loading' }
}

export const useInstruments = () => useRemote('instruments', fetchInstruments)

/** id → nombre legible de cada instrumento del catálogo del motor (#861). */
export type InstrumentNames = Readonly<Record<string, string>>

/**
 * Los nombres del catálogo, o nada mientras carga, sin gateway o con una respuesta que no es la del
 * contrato (los nombres son solo para mostrar: nunca rompen la vista).
 */
export const catalogNames = (catalog: Remote<GatewayInstruments>): InstrumentNames =>
  catalog.status === 'ok' && Array.isArray(catalog.data?.instruments)
    ? Object.fromEntries(
        catalog.data.instruments
          .filter((i) => typeof i?.id === 'string' && typeof i?.name === 'string')
          .map((i) => [i.id, i.name]),
      )
    : {}

/** Los nombres legibles del catálogo (`GET /api/v1/instruments`), para no mostrar el id solo. */
export const useInstrumentNames = (): InstrumentNames => catalogNames(useInstruments())

/** El nombre legible de un instrumento; el id si el catálogo no lo tiene (IBKR, sin gateway). */
export const instrumentName = (names: InstrumentNames, id: string): string => names[id] ?? id

/** "S&P 500 (US500)" para textos corridos; el id solo si el catálogo no tiene nombre. */
export const instrumentLabel = (names: InstrumentNames, id: string): string =>
  names[id] && names[id] !== id ? `${names[id]} (${id})` : id

/** La vista de un instrumento, timeframe y fuente; `null` mientras no se sepa cuál. */
export function useLiquidityView(
  sel: { instrument: string; timeframe: ViewTimeframe; source?: SourceChoice } | null,
): Remote<LiquidityViewData> {
  return useRemote(
    sel && `${sel.instrument}|${sel.timeframe}|${sel.source ?? 'ig'}`,
    (signal) => fetchLiquidityView(sel!.instrument, sel!.timeframe, signal, sel!.source),
    REFRESH_MS,
  )
}
