/**
 * Script de Pine para TradingView (#944): `GET /api/v1/pine` (`contracts/pine_export.v1`). El
 * motor escribe su vista de liquidez como un indicador de Pine con los valores adentro; la UI solo
 * lo pide y lo ofrece para copiar o descargar. Es una foto con su fecha (UTC) y solo informativa.
 */
import type { ViewSource, ViewTimeframe } from '@/lib/liquidity-contracts'

/** `contracts/pine_export.v1`. */
export type PineExport = {
  instrument_id: string
  timeframe: ViewTimeframe
  source: ViewSource['id']
  generated_at: string
  as_of: string | null
  pine_version: 6
  filename: string
  counts: {
    liquidity_levels: number
    support_resistance: number
    pivots: number
    signals: number
  }
  truncated: boolean
  script: string
}

export function pineUrl(instrument: string, timeframe: ViewTimeframe, source: ViewSource['id']) {
  return (
    `/api/v1/pine?instrument=${encodeURIComponent(instrument)}&timeframe=${timeframe}` +
    (source === 'ig' ? '' : `&source=${source}`)
  )
}

export async function fetchPine(
  instrument: string,
  timeframe: ViewTimeframe,
  source: ViewSource['id'],
): Promise<PineExport> {
  const res = await fetch(pineUrl(instrument, timeframe, source), {
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as PineExport
}
