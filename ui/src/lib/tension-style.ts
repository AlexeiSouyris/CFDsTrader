/**
 * Colores y nombres de las bandas del Índice de Tensión de Chokepoints (#1119). Las bandas salen
 * de config (las manda el motor en `method.bands`); acá solo se elige cómo se ven.
 */
import type { GatewayChokepointTension } from '@/lib/chokepoints-contracts'

/** Colores de las bandas, de la más baja a la más alta (las bandas salen de config). */
const BAND_COLORS = ['#4fa883', '#c9b03a', '#d39b36', '#d2493d'] as const
const NO_DATA = '#8b94a3'

const BAND_LABEL: Record<string, string> = {
  baja: 'baja',
  moderada: 'moderada',
  alta: 'alta',
  critica: 'crítica',
  sin_datos: 'sin datos',
}

export const bandLabel = (band: string) => BAND_LABEL[band] ?? band.replace(/_/g, ' ')

/** Color de una banda según su lugar en `method.bands`. */
export function bandColor(data: GatewayChokepointTension | null, band: string): string {
  const i = data?.method.bands.findIndex((b) => b.name === band) ?? -1
  if (i < 0) return NO_DATA
  const n = data?.method.bands.length ?? 1
  const k = n <= 1 ? 0 : Math.round((i * (BAND_COLORS.length - 1)) / (n - 1))
  return BAND_COLORS[k]
}
