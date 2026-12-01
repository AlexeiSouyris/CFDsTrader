/**
 * Alertas compuestas (#1121): lo que el motor evaluó y avisó (`/api/v1/alerts/composite`).
 * - `CompositeAlerts`: en el Diario, el estado de cada regla y los últimos avisos (la entrada del
 *   Diario), con la opción de recibir una notificación del navegador.
 * - `CompositeAlertNotifier`: en toda la app, un toast por cada aviso nuevo y, si se pidió, una
 *   notificación del navegador. La primera vez solo recuerda hasta dónde vio: no muestra avisos
 *   viejos.
 * SOLO AVISOS: no crean, cambian ni frenan órdenes. La UI no calcula nada.
 */
import { Bell, BellOff, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import {
  useCompositeAlerts,
  type CompositeAlertEvent,
  type CompositeCondition,
} from '@/lib/composite-alerts-api'
import { dateTimeUtc } from '@/lib/format'
import { cn } from '@/lib/utils'

const SEEN_KEY = 'cfds.composite-alerts.seen'
const NOTIFY_KEY = 'cfds.composite-alerts.notify'
/** Segundos que queda un toast en pantalla. */
const TOAST_SECS = 12

function read(key: string): unknown {
  try {
    return JSON.parse(localStorage.getItem(key) ?? 'null') as unknown
  } catch {
    return null
  }
}
function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Sin almacenamiento: vale para esta visita.
  }
}

function Conditions({ list }: { list: CompositeCondition[] }) {
  return (
    <ul className="grid gap-0.5 text-[11.5px] text-muted-foreground">
      {list.map((c) => (
        <li key={c.label} data-met={c.met}>
          <span aria-hidden>{c.met ? '✓' : '·'}</span> {c.label}
          {' — '}
          {c.observed === null ? 'sin dato' : `valor ${c.observed}`}
        </li>
      ))}
    </ul>
  )
}

/** Panel del Diario: reglas, avisos y notificación del navegador. */
export function CompositeAlerts() {
  const remote = useCompositeAlerts()
  const [notify, setNotify] = useState(() => read(NOTIFY_KEY) === true)
  const canNotify = typeof Notification !== 'undefined'
  const toggle = async () => {
    if (notify) {
      setNotify(false)
      write(NOTIFY_KEY, false)
      return
    }
    if (!canNotify) return
    const p =
      Notification.permission === 'granted' ? 'granted' : await Notification.requestPermission()
    setNotify(p === 'granted')
    write(NOTIFY_KEY, p === 'granted')
  }
  return (
    <section aria-labelledby="composite-title" className="grid gap-2" data-composite-alerts>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3
          id="composite-title"
          className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
        >
          Alertas compuestas
        </h3>
        {canNotify && (
          <button
            type="button"
            aria-pressed={notify}
            onClick={() => void toggle()}
            className={cn(
              'inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-[11.5px] font-semibold',
              notify ? 'border-primary text-foreground' : 'border-border text-muted-foreground',
            )}
          >
            {notify ? (
              <Bell className="size-3.5" aria-hidden />
            ) : (
              <BellOff className="size-3.5" aria-hidden />
            )}
            Notificarme en el navegador
          </button>
        )}
      </div>
      {remote.status !== 'ok' ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          {remote.status === 'loading'
            ? 'Pidiendo las alertas compuestas al gateway…'
            : 'Sin conexión con el gateway: las alertas compuestas no están.'}
        </p>
      ) : (
        <>
          <p className="text-[11.5px] text-muted-foreground">{remote.data.notice}</p>
          <ul className="grid gap-2" aria-label="Reglas">
            {remote.data.rules.map((r) => (
              <li key={r.id} data-rule={r.id} data-met={r.met} className="grid gap-0.5">
                <span className="text-[12.5px] font-semibold">
                  {r.name}{' '}
                  <span className="font-normal text-muted-foreground">
                    {r.met ? '· se cumple ahora' : '· no se cumple'}
                  </span>
                </span>
                <Conditions list={r.conditions} />
              </li>
            ))}
          </ul>
          <h4 className="pt-1 text-[11px] font-bold text-muted-foreground">Avisos</h4>
          {remote.data.events.length === 0 ? (
            <p className="text-[12.5px] text-muted-foreground">Todavía no hubo avisos.</p>
          ) : (
            <ul className="grid divide-y divide-border" aria-label="Avisos">
              {remote.data.events.map((e) => (
                <li key={e.seq} className="grid gap-0.5 py-2">
                  <span className="text-[11px] text-muted-foreground tabular-nums">
                    <time dateTime={e.fired_at}>{dateTimeUtc(e.fired_at)}</time>
                  </span>
                  <span className="text-[13px] font-semibold">{e.rule_name}</span>
                  <Conditions list={e.conditions} />
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </section>
  )
}

/** Toasts y notificación del navegador para los avisos nuevos. */
export function CompositeAlertNotifier() {
  const remote = useCompositeAlerts()
  // Hasta dónde se vio al abrir la app; null = primera vez (no se muestran avisos viejos).
  const [seenAtStart] = useState(() => {
    const v = read(SEEN_KEY)
    return typeof v === 'number' ? v : null
  })
  const [dismissed, setDismissed] = useState<ReadonlySet<number>>(() => new Set())
  const notified = useRef(new Set<number>())
  const events = remote.status === 'ok' ? remote.data.events : null
  const toasts: CompositeAlertEvent[] =
    events && seenAtStart !== null
      ? events
          .filter((e) => e.seq > seenAtStart && !dismissed.has(e.seq))
          .sort((a, b) => a.seq - b.seq)
          .slice(-4)
      : []

  // Recordar hasta dónde se vio y, si se pidió, una notificación por aviso nuevo.
  useEffect(() => {
    if (!events) return
    const seen = read(SEEN_KEY)
    const max = events.reduce((m, e) => Math.max(m, e.seq), typeof seen === 'number' ? seen : 0)
    write(SEEN_KEY, max)
    if (seenAtStart === null) return
    const fresh = events.filter((e) => e.seq > seenAtStart && !notified.current.has(e.seq))
    for (const e of fresh) notified.current.add(e.seq)
    if (
      fresh.length === 0 ||
      read(NOTIFY_KEY) !== true ||
      typeof Notification === 'undefined' ||
      Notification.permission !== 'granted'
    )
      return
    for (const e of fresh) {
      try {
        new Notification(`Alerta compuesta: ${e.rule_name}`, {
          body: 'Solo un aviso, no una orden ni una recomendación. Detalle en el Diario.',
          tag: `cfds-composite-${e.seq}`,
        })
      } catch {
        // Navegadores que no dejan crear avisos desde la página: queda el toast.
      }
    }
  }, [events, seenAtStart])

  // Cada toast se va solo a los TOAST_SECS segundos (el más viejo primero).
  const oldest = toasts[0]?.seq
  useEffect(() => {
    if (oldest === undefined) return
    const t = setTimeout(() => setDismissed((d) => new Set(d).add(oldest)), TOAST_SECS * 1000)
    return () => clearTimeout(t)
  }, [oldest])

  // Sin toasts no hay región: no compite con los `status` de las vistas.
  if (toasts.length === 0) return null
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed right-3 bottom-20 z-50 grid w-[min(22rem,calc(100vw-1.5rem))] gap-2 md:bottom-4"
    >
      {toasts.map((e) => (
        <div
          key={e.seq}
          data-composite-toast
          className="pointer-events-auto grid gap-0.5 rounded-lg border border-border bg-card p-3 text-[12.5px] shadow-lg"
        >
          <div className="flex items-start justify-between gap-2">
            <span className="font-semibold">Alerta compuesta: {e.rule_name}</span>
            <button
              type="button"
              aria-label="Cerrar aviso"
              onClick={() => setDismissed((d) => new Set(d).add(e.seq))}
              className="text-muted-foreground hover:text-foreground"
            >
              <X className="size-3.5" aria-hidden />
            </button>
          </div>
          <span className="text-[11px] text-muted-foreground">
            {dateTimeUtc(e.fired_at)} · solo un aviso, no una orden. Detalle en el Diario.
          </span>
        </div>
      ))}
    </div>
  )
}
