/**
 * Alertas compuestas (#1121), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/alerts/composite` | `gateway_composite_alerts.v1` |
 *
 * El motor evalúa las reglas de `config/composite_alerts.toml` y guarda los avisos. SOLO AVISOS:
 * no crean, cambian ni frenan órdenes. La UI los muestra tal cual, sin cálculos.
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export type CompositeCondition = { label: string; observed: string | null; met: boolean }

/** Un aviso guardado (`composite_alert_event.v1`). */
export type CompositeAlertEvent = {
  seq: number
  rule_id: string
  rule_name: string
  fired_at: string
  conditions: CompositeCondition[]
}

/** `gateway_composite_alerts.v1`. */
export type GatewayCompositeAlerts = {
  as_of: string
  notice: string
  rules: { id: string; name: string; met: boolean; conditions: CompositeCondition[] }[]
  events: CompositeAlertEvent[]
}

export async function fetchCompositeAlerts(signal?: AbortSignal): Promise<GatewayCompositeAlerts> {
  const res = await fetch('/api/v1/alerts/composite', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayCompositeAlerts> | null
  if (!body || !Array.isArray(body.rules) || !Array.isArray(body.events)) {
    throw new Error('el gateway respondió algo que no es gateway_composite_alerts.v1')
  }
  return body as GatewayCompositeAlerts
}

export const useCompositeAlerts = () =>
  useRemote('composite-alerts', fetchCompositeAlerts, REFRESH_MS)
