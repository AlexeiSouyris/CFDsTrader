/**
 * Los cálculos de los widgets «Interactivo» de la Academia (#925), pedidos al motor:
 *
 * | Ruta | Contrato | Lección |
 * |---|---|---|
 * | `GET /api/v1/academy/tools/r?size=&stop=&points=` (o `&money=`) | `academy_tool_r.v1` | 7.1 |
 * | `GET /api/v1/academy/tools/streak?equity=` | `academy_tool_streak.v1` | 7.4 |
 *
 * La UI no hace cuentas (CLAUDE.md §1): manda los números como texto decimal y muestra lo que
 * vuelve. Decimales siempre como texto.
 */
import { request } from '@/lib/paper-api'

const BASE = '/api/v1/academy/tools'

/** `academy_tool_r.v1`. */
export type RMeasures = {
  size_per_point: string
  stop_points: string
  one_r: string
  points: string
  money: string
  r: string
}

/** `academy_tool_streak.v1#/properties/steps/items`. */
export type StreakStep = {
  n: number
  equity_before: string
  drawdown_pct: string
  factor: string
  risk_pct: string
  risk_money: string
  equity_after: string
  drawdown_after_pct: string
  kill_switch: boolean
}

/** `academy_tool_streak.v1`. */
export type Streak = {
  equity: string
  risk_per_trade_pct: string
  max_drawdown_pct: string
  max_daily_loss_pct: string
  kill_switch_equity: string
  steps: StreakStep[]
}

const q = (params: Record<string, string>) => new URLSearchParams(params).toString()

export const fetchRMeasures = (
  p: { size: string; stop: string } & ({ points: string } | { money: string }),
  signal?: AbortSignal,
) => request<RMeasures>(`${BASE}/r?${q(p)}`, { signal })

export const fetchStreak = (equity: string, signal?: AbortSignal) =>
  request<Streak>(`${BASE}/streak?${q({ equity })}`, { signal })
