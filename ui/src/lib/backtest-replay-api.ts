/**
 * El backtest visual en el gateway (#965). La UI **solo pide**: el motor corre el backtest
 * (`cfds_backtest::replay`) y manda la línea de tiempo. Además guarda, solo en memoria, la
 * estrategia que el Laboratorio mandó a reproducir.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/backtest/replay/options` | `backtest_replay.v1#/$defs/options` |
 * | `POST /api/v1/backtest/replay` | `$defs/request` → `backtest_replay.v1` |
 *
 * El `POST` lleva la cabecera anti-CSRF `x-cfds-token`, que pone el proxy (como el Laboratorio).
 */
import type { BacktestReplay, ReplayOptions, ReplayRequest } from '@/lib/backtest-replay-contracts'
import type { StrategySpec } from '@/lib/lab-contracts'
import { useRemote } from '@/lib/liquidity-api'
import { request } from '@/lib/paper-api'

export const fetchReplayOptions = (signal?: AbortSignal) =>
  request<ReplayOptions>('/api/v1/backtest/replay/options', { signal })

/** Instrumentos, su período de investigación y el tope de días. */
export const useReplayOptions = () => useRemote('backtest-replay-options', fetchReplayOptions)

export const runReplay = (body: ReplayRequest, signal?: AbortSignal) =>
  request<BacktestReplay>('/api/v1/backtest/replay', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    signal,
  })

/** La spec que el Laboratorio mandó a reproducir (la última). Vive mientras la pestaña esté abierta. */
let labSpec: StrategySpec | null = null

export const sendSpecToReplay = (spec: StrategySpec) => {
  labSpec = spec
}

export const replaySpec = (): StrategySpec | null => labSpec
