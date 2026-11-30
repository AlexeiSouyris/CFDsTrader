/**
 * La vista de 15 m que usan los interactivos de la Academia con capas del motor (#925): la del
 * instrumento por omisión o, si no tiene velas con capas, la del siguiente del catálogo. Solo pide;
 * no calcula nada.
 */
import { fetchInstruments, fetchLiquidityView } from '@/lib/liquidity-api'
import type { LiquidityViewData } from '@/lib/liquidity-contracts'

/** La primera vista con `analysis.layers` y más de `minCandles` velas (o la última que probó). */
export async function viewWithLayers(
  minCandles: number,
  signal?: AbortSignal,
): Promise<LiquidityViewData> {
  const i = await fetchInstruments(signal)
  const ids = [i.default_instrument, ...i.instruments.map((x) => x.id)]
  let last: LiquidityViewData | null = null
  for (const id of [...new Set(ids)]) {
    last = await fetchLiquidityView(id, '15m', signal)
    if (last.analysis?.layers && last.candles.length > minCandles) return last
  }
  if (!last) throw new Error('el catálogo no tiene instrumentos')
  return last
}
