/**
 * Lección 1.2 (#925): el resultado de una posición de ejemplo lo calcula el motor.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/academy/widgets/position_pnl` | `academy_position_pnl.v1#/$defs/request` → `academy_position_pnl.v1` |
 *
 * Sin efectos: no guarda nada ni toca el riesgo, el paper ni las órdenes.
 */
import { request } from '@/lib/paper-api'

export type Side = 'long' | 'short'

/** `academy_position_pnl.v1#/$defs/request`: precios y tamaño como string decimal. */
export type PositionPnlRequest = { side: Side; size: string; entry: string; exit: string }

/** `academy_position_pnl.v1`. */
export type PositionPnl = PositionPnlRequest & {
  /** puntos a favor de la posición (negativo: en contra) */
  points: string
  /** points × size, antes de costos */
  result: string
}

export const fetchPositionPnl = (req: PositionPnlRequest, signal?: AbortSignal) =>
  request<PositionPnl>('/api/v1/academy/widgets/position_pnl', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
    signal,
  })
