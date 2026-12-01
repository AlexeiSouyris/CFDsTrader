/**
 * La estrategia que el Laboratorio manda a correr en el barrido de variantes (#1028), guardada
 * solo en memoria. El backtest visual de antes (#965, `POST /api/v1/backtest/replay`) ya no se
 * pide desde la UI desde #1065.
 */
import type { StrategySpec } from '@/lib/lab-contracts'

/** La spec que el Laboratorio mandó a reproducir (la última). Vive mientras la pestaña esté abierta. */
let labSpec: StrategySpec | null = null

export const sendSpecToReplay = (spec: StrategySpec) => {
  labSpec = spec
}

export const replaySpec = (): StrategySpec | null => labSpec
