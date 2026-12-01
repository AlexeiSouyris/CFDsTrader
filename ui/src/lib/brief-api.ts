/**
 * Brief diario desde el gateway (#1123, épica #1031), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/brief` | `daily_brief.v1`: el último brief guardado |
 * | `GET /api/v1/brief?date=AAAA-MM-DD` | `daily_brief.v1`: el de ese día |
 *
 * El texto lo escribió el modelo local y lo validó Python (cada oración cita sus hechos); la UI
 * solo lo muestra y enlaza cada [n] con su dato.
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export type FactKind =
  'overnight' | 'calendar' | 'news' | 'chokepoint' | 'conflict' | 'eia' | 'vix' | 'treasury'

export interface BriefFact {
  n: number
  kind: FactKind
  text: string
  source: string
  key: string
  as_of: string
  panel: string
}

export interface DailyBrief {
  brief_date: string
  generated_at: string
  generator: 'llm' | 'plantilla'
  model: { name: string; digest: string | null } | null
  prompt_version: string
  prompt_sha256: string
  attempts: number
  rejected: { attempt: number; errors: string[] }[]
  text: string
  disclaimer: string
  facts: BriefFact[]
}

/** El gateway respondió con un estado de error (404 = no hay brief de ese día). */
export class BriefError extends Error {
  readonly status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

export async function fetchBrief(date?: string, signal?: AbortSignal): Promise<DailyBrief> {
  const url = date ? `/api/v1/brief?date=${encodeURIComponent(date)}` : '/api/v1/brief'
  const res = await fetch(url, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new BriefError(res.status, `el gateway respondió ${res.status}`)
  return (await res.json()) as DailyBrief
}

export const useBrief = () => useRemote('brief', (s) => fetchBrief(undefined, s), REFRESH_MS)

/** Un pedazo del texto: texto común o una cita `[n]`. */
export type BriefPart = { kind: 'text'; text: string } | { kind: 'cite'; n: number }

/** Parte un párrafo en texto y citas `[n]`. */
export function briefParts(text: string): BriefPart[] {
  const out: BriefPart[] = []
  let last = 0
  for (const m of text.matchAll(/\[(\d{1,3})\]/g)) {
    if (m.index > last) out.push({ kind: 'text', text: text.slice(last, m.index) })
    out.push({ kind: 'cite', n: Number(m[1]) })
    last = m.index + m[0].length
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) })
  return out
}

/** Los párrafos del brief (separados por líneas en blanco o saltos de línea). */
export const briefParagraphs = (text: string) =>
  text
    .split(/\n+/)
    .map((p) => p.trim())
    .filter(Boolean)

/** Nombre corto de la vista a la que lleva un hecho. */
export const PANEL_LABEL: Record<string, string> = {
  liquidez: 'Liquidez',
  noticias: 'Noticias',
  energia: 'Energía',
  panel: 'Panel',
  graficos: 'Gráficos',
}
