/**
 * Alertas de TradingView (#944): las que recibió el webhook del gateway (`tradingview_alert.v1`),
 * en la Terminal (pestaña "Alertas TV") y en el Diario. SOLO INFORMATIVAS: no disparan ni cambian
 * órdenes, y la UI no les hace cuentas; muestra lo que guardó el motor, con la hora en UTC.
 */
import { useId } from 'react'

import { dateTimeUtc } from '@/lib/format'
import { useTradingViewAlerts, type TradingViewAlert } from '@/lib/tradingview-api'

function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

function Row({ a }: { a: TradingViewAlert }) {
  const where = [a.exchange && a.ticker ? `${a.exchange}:${a.ticker}` : a.ticker, a.interval]
    .filter(Boolean)
    .join(' · ')
  return (
    <li className="grid gap-0.5 py-2">
      <span className="text-[11px] text-muted-foreground tabular-nums">
        <time dateTime={a.received_at}>{dateTimeUtc(a.received_at)}</time>
        {where && (
          <>
            {' · '}
            <span className="font-bold">{where}</span>
          </>
        )}
        {a.price && <> · precio en TradingView {a.price}</>}
      </span>
      <span className="text-[13px] leading-snug break-words">{a.message}</span>
    </li>
  )
}

export function TradingViewAlerts({ max }: { max?: number }) {
  const alerts = useTradingViewAlerts()
  const titleId = useId()
  return (
    <section aria-labelledby={titleId} className="min-w-0" data-tradingview-alerts>
      <h3
        id={titleId}
        className="mb-1 text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Alertas de TradingView
      </h3>
      <p className="text-[11.5px] text-muted-foreground">
        Solo informativas: el motor las guarda y las muestra, pero no las usa para decidir ni para
        enviar órdenes.
      </p>
      {alerts.status === 'ok' ? (
        alerts.data.length === 0 ? (
          <Note>Todavía no llegó ninguna alerta de TradingView.</Note>
        ) : (
          <ul className="divide-y divide-border">
            {alerts.data.slice(0, max).map((a) => (
              <Row key={a.seq} a={a} />
            ))}
          </ul>
        )
      ) : alerts.status === 'loading' ? (
        <Note>Pidiendo las alertas al gateway…</Note>
      ) : (
        <Note>Sin conexión con el gateway: no hay alertas para mostrar.</Note>
      )}
    </section>
  )
}
