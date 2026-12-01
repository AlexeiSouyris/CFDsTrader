/**
 * Sala de Situación (#1076): una vista de pared con los paneles que ya existen en mosaico. El globo
 * AIS (chico y de solo mirar), los precios de la lista, los relojes, el estado de los pasos
 * estrechos, su índice de tensión (#1119), lo último de noticias y calendario, el VIX, las alertas
 * de TradingView y el brief diario (#1123).
 *
 * Un panel tiene el foco (más grande) y el foco rota cada N segundos (se elige y se recuerda en este
 * navegador). Teclado: espacio pausa o sigue, flechas cambian el foco y Esc sale (o deja la
 * pantalla completa). Con movimiento reducido arranca en pausa. Pantalla completa y pantalla
 * encendida (wake lock) son opcionales. Solo muestra lo que manda el motor: no calcula nada.
 */
import { Maximize2, Minimize2, Pause, Play, SunMedium } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'

import { AisGlobe, type GlobeChokepoint } from '@/components/ui/ais-globe/ais-globe'
import { STATE_STYLE } from '@/components/ui/ais-globe/styles'
import { TensionList } from '@/components/ui/chokepoint-tension'
import { Segmented } from '@/components/ui/segmented'
import type { GatewayAisTrack } from '@/lib/ais-contracts'
import { useAisStatus, useAisVessels } from '@/lib/ais-api'
import { useTension } from '@/lib/chokepoints-api'
import { VIX_LABEL } from '@/lib/analysis-layers'
import { useChartCatalog } from '@/lib/chart-slots'
import { dateTimeUtc, decimal, signed } from '@/lib/format'
import { instrumentName, useLiquidityView } from '@/lib/liquidity-api'
import { clockText } from '@/lib/market-clocks'
import { ibkrSummaries, useMarketSummaries } from '@/lib/market-summary'
import { briefParagraphs, useBrief } from '@/lib/brief-api'
import { useCalendar, useNews } from '@/lib/news-api'
import { useTradingViewAlerts } from '@/lib/tradingview-api'
import { cn } from '@/lib/utils'

/** Los relojes de la sala: UTC y las plazas de las sesiones, de oeste a este. */
const CLOCKS = [
  { label: 'UTC', zone: 'UTC' },
  { label: 'Nueva York', zone: 'America/New_York' },
  { label: 'Londres', zone: 'Europe/London' },
  { label: 'Fráncfort', zone: 'Europe/Berlin' },
  { label: 'Tokio', zone: 'Asia/Tokyo' },
] as const

/** Cada cuántos segundos rota el foco. */
const SALA_INTERVALS = [10, 20, 30, 60] as const
type Interval = (typeof SALA_INTERVALS)[number]
const SALA_KEY = 'cfdstrader.sala'

function loadInterval(): Interval {
  try {
    const v = (JSON.parse(localStorage.getItem(SALA_KEY) ?? 'null') as { interval?: unknown })
      ?.interval
    return (SALA_INTERVALS as readonly unknown[]).includes(v) ? (v as Interval) : 20
  } catch {
    return 20
  }
}

function saveInterval(interval: Interval) {
  try {
    localStorage.setItem(SALA_KEY, JSON.stringify({ interval }))
  } catch {
    // sin almacenamiento: vale para esta visita
  }
}

const REDUCED = '(prefers-reduced-motion: reduce)'
const prefersReduced = () => window.matchMedia?.(REDUCED).matches === true
const subscribeReduced = (on: () => void) => {
  const mq = window.matchMedia?.(REDUCED)
  mq?.addEventListener?.('change', on)
  return () => mq?.removeEventListener?.('change', on)
}

function useNow(every: number): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), every)
    return () => window.clearInterval(t)
  }, [every])
  return now
}

/** Un atajo de una tecla no debe saltar mientras se escribe o se usa un control. */
const typing = (t: EventTarget | null) =>
  t instanceof HTMLElement &&
  (t.isContentEditable || ['INPUT', 'SELECT', 'TEXTAREA', 'CANVAS'].includes(t.tagName))

type Tile = { id: string; title: string; body: ReactNode }

export function SalaView({ onExit }: { onExit?: () => void }) {
  const reduced = useSyncExternalStore(subscribeReduced, prefersReduced, () => false)
  const [interval, setIntervalState] = useState<Interval>(loadInterval)
  // con movimiento reducido, el foco no rota solo: se mueve con las flechas
  const [paused, setPaused] = useState(reduced)
  const [focus, setFocus] = useState(0)
  const root = useRef<HTMLDivElement>(null)
  const [full, setFull] = useState(false)
  const awake = useWakeLock()

  const tiles: Tile[] = [
    { id: 'globo', title: 'Globo AIS', body: <GlobeTile reduced={reduced} /> },
    { id: 'precios', title: 'Precios', body: <PricesTile /> },
    { id: 'relojes', title: 'Relojes', body: <ClocksTile /> },
    { id: 'pasos', title: 'Pasos estrechos', body: <ChokepointsTile /> },
    { id: 'tension', title: 'Índice de tensión', body: <TensionTile /> },
    { id: 'noticias', title: 'Noticias y calendario', body: <NewsTile /> },
    { id: 'riesgo', title: 'VIX y US10Y', body: <RiskTile /> },
    { id: 'alertas', title: 'Alertas de TradingView', body: <AlertsTile /> },
    { id: 'brief', title: 'Brief diario', body: <BriefTile /> },
  ]
  const n = tiles.length
  const step = (k: number) => setFocus((f) => (f + k + n) % n)

  useEffect(() => {
    if (paused) return
    const t = window.setInterval(() => setFocus((f) => (f + 1) % n), interval * 1000)
    return () => window.clearInterval(t)
  }, [paused, interval, n])

  useEffect(() => {
    const onChange = () => setFull(document.fullscreenElement === root.current)
    document.addEventListener('fullscreenchange', onChange)
    return () => document.removeEventListener('fullscreenchange', onChange)
  }, [])

  // el último `onExit`, sin volver a registrar el oyente
  const exit = useRef(onExit)
  useEffect(() => {
    exit.current = onExit
  })
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return
      if (typing(e.target) || document.querySelector('dialog[open]')) return
      if (e.key === ' ') {
        e.preventDefault()
        setPaused((p) => !p)
      } else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
        e.preventDefault()
        step(1)
      } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
        e.preventDefault()
        step(-1)
      } else if (e.key === 'Escape' && !document.fullscreenElement) {
        // en pantalla completa, Esc la deja (lo hace el navegador); si no, sale de la sala
        exit.current?.()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
    // `step` solo usa `n`, que no cambia
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const toggleFull = () => {
    if (document.fullscreenElement) void document.exitFullscreen?.().catch(() => {})
    else void root.current?.requestFullscreen?.().catch(() => {})
  }
  const canFull = typeof document !== 'undefined' && document.fullscreenEnabled === true

  const btn =
    'inline-flex h-8 items-center gap-1.5 rounded-section border border-border px-2.5 text-[12px] font-bold text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring'

  return (
    <div
      ref={root}
      data-section="sala"
      data-paused={paused || undefined}
      className="grid min-w-0 gap-3 bg-background [&:fullscreen]:overflow-auto [&:fullscreen]:p-4"
    >
      <div
        className="flex flex-wrap items-center gap-2"
        role="toolbar"
        aria-label="Controles de la sala"
      >
        <button
          type="button"
          aria-pressed={!paused}
          onClick={() => setPaused((p) => !p)}
          className={btn}
        >
          {paused ? (
            <Play className="size-3.5" aria-hidden />
          ) : (
            <Pause className="size-3.5" aria-hidden />
          )}
          {paused ? 'Rotar el foco' : 'Pausar'}
        </button>
        <Segmented
          label="Cada cuántos segundos rota el foco"
          options={SALA_INTERVALS.map((s) => `${s} s`)}
          value={`${interval} s`}
          onChange={(v) => {
            const next = Number.parseInt(v, 10) as Interval
            setIntervalState(next)
            saveInterval(next)
          }}
        />
        {canFull && (
          <button type="button" aria-pressed={full} onClick={toggleFull} className={btn}>
            {full ? (
              <Minimize2 className="size-3.5" aria-hidden />
            ) : (
              <Maximize2 className="size-3.5" aria-hidden />
            )}
            Pantalla completa
          </button>
        )}
        {awake.supported && (
          <button type="button" aria-pressed={awake.on} onClick={awake.toggle} className={btn}>
            <SunMedium className="size-3.5" aria-hidden />
            Pantalla encendida
          </button>
        )}
        <span className="ml-auto text-[11px] text-muted-foreground max-sm:hidden">
          <kbd>Espacio</kbd> pausa · <kbd>←</kbd> <kbd>→</kbd> foco · <kbd>Esc</kbd> sale
        </span>
      </div>

      <p className="sr-only" aria-live="polite">
        Foco: {tiles[focus].title}
        {paused ? ' (en pausa)' : ''}
      </p>

      <div className="grid min-w-0 grid-flow-dense gap-px overflow-hidden rounded-section border border-border bg-border md:grid-cols-2 xl:grid-cols-4">
        {tiles.map((t, i) => (
          <section
            key={t.id}
            data-sala-tile={t.id}
            data-focus={i === focus || undefined}
            aria-labelledby={`sala-${t.id}`}
            onClick={() => setFocus(i)}
            className={cn(
              'relative grid min-w-0 content-start gap-2 bg-section p-3',
              !reduced && 'transition-colors',
              i === focus && 'md:col-span-2 md:row-span-2 bg-card',
            )}
          >
            <h2
              id={`sala-${t.id}`}
              className={cn(
                'flex items-center gap-2 font-mono text-[11px] font-bold tracking-[0.12em] uppercase',
                i === focus ? 'text-primary' : 'text-info',
              )}
            >
              {i === focus && <span aria-hidden className="size-1.5 rounded-full bg-primary" />}
              {t.title}
            </h2>
            {t.body}
          </section>
        ))}
      </div>
      <p className="text-[11px] text-muted-foreground">
        Todo es contexto, tal como lo manda el motor: no son señales ni recomendaciones.
      </p>
    </div>
  )
}

/** Pantalla encendida (Screen Wake Lock), si el navegador la tiene. Se suelta al salir. */
function useWakeLock() {
  type Sentinel = { release: () => Promise<void> }
  type WakeLock = { request: (t: 'screen') => Promise<Sentinel> }
  const api =
    typeof navigator !== 'undefined'
      ? (navigator as Navigator & { wakeLock?: WakeLock }).wakeLock
      : undefined
  const [on, setOn] = useState(false)
  const lock = useRef<Sentinel | null>(null)
  useEffect(() => {
    if (!on || !api) return
    let alive = true
    const take = () => {
      if (document.visibilityState !== 'visible') return
      api
        .request('screen')
        .then((s) => {
          if (alive) lock.current = s
          else void s.release()
        })
        .catch(() => setOn(false))
    }
    take()
    // el navegador la suelta al esconder la pestaña: se pide de nuevo al volver
    document.addEventListener('visibilitychange', take)
    return () => {
      alive = false
      document.removeEventListener('visibilitychange', take)
      void lock.current?.release().catch(() => {})
      lock.current = null
    }
  }, [on, api])
  return { supported: !!api, on, toggle: () => setOn((v) => !v) }
}

const quiet = (text: string) => <p className="text-[12px] text-muted-foreground">{text}</p>

const NO_TRACKS: ReadonlyMap<string, GatewayAisTrack> = new Map()
const noop = () => {}

function GlobeTile({ reduced }: { reduced: boolean }) {
  const ships = useAisVessels()
  const status = useAisStatus()
  const now = useNow(60_000)
  const vessels = ships.status === 'ok' ? ships.data.vessels : []
  const st = status.status === 'ok' ? status.data : null
  const gates: GlobeChokepoint[] = (st?.chokepoints ?? []).map((c) => ({
    id: c.chokepoint_id,
    name: c.name,
    lat: c.lat,
    lon: c.lon,
    state: c.status?.state ?? 'sin_datos',
  }))
  return (
    <div className="grid gap-1" data-sala-globe>
      <AisGlobe
        vessels={vessels}
        ports={st?.ports ?? []}
        chokepoints={gates}
        tracks={NO_TRACKS}
        selected={null}
        onSelect={noop}
        now={now}
        label="Globo AIS de la sala: buques, puertos y pasos estrechos"
        motion={reduced ? 'reduced' : 'full'}
        className="aspect-square max-h-[420px] w-full"
      />
      <p className="text-[11px] text-muted-foreground">
        {ships.status === 'ok'
          ? `${vessels.length} buques · AIS al ${dateTimeUtc(ships.data.as_of)}`
          : ships.status === 'loading'
            ? 'Pidiendo los buques…'
            : 'Sin buques: el gateway no respondió.'}
      </p>
    </div>
  )
}

function PricesTile() {
  const { instruments, names } = useChartCatalog()
  const broker = useMarketSummaries(instruments)
  const ibkr = useMarketSummaries([], ibkrSummaries)
  const rows = [
    ...broker.rows.map((r) => ({ ...r, feed: null as string | null })),
    ...ibkr.rows.map((r) => ({ ...r, feed: 'IBKR' })),
  ]
  if (rows.length === 0) return quiet('Sin precios todavía.')
  return (
    <div className="grid gap-1">
      <ul className="grid gap-px">
        {rows.map((r) => (
          <li
            key={`${r.feed ?? ''}${r.instrument_id}`}
            className="flex items-baseline justify-between gap-3 font-mono text-[12.5px] tabular-nums"
          >
            <span className="min-w-0 truncate font-sans font-semibold">
              {r.feed ? `${r.instrument_id} · ${r.feed}` : instrumentName(names, r.instrument_id)}
            </span>
            <span className="flex shrink-0 items-baseline gap-2">
              {r.last ? decimal(r.last) : '—'}
              {r.change_pct && (
                <span
                  className={cn(
                    'text-[11px]',
                    r.change_pct.trim().startsWith('-') ? 'text-down' : 'text-up',
                  )}
                >
                  {signed(r.change_pct, 2)} %
                </span>
              )}
            </span>
          </li>
        ))}
      </ul>
      <p className="text-[11px] text-muted-foreground">
        {broker.label}
        {ibkr.rows.length > 0 ? ` · ${ibkr.label}` : ''}
      </p>
    </div>
  )
}

function ClocksTile() {
  const now = new Date(useNow(1_000))
  return (
    <ul className="grid grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))] gap-2">
      {CLOCKS.map((c) => (
        <li key={c.zone} className="grid gap-0.5">
          <span className="text-[11px] font-semibold text-muted-foreground">{c.label}</span>
          <time
            dateTime={now.toISOString()}
            className="font-mono text-[22px] font-bold tabular-nums"
          >
            {clockText(now, c.zone, true)}
          </time>
        </li>
      ))}
    </ul>
  )
}

function ChokepointsTile() {
  const status = useAisStatus()
  if (status.status === 'loading') return quiet('Pidiendo el estado al motor…')
  if (status.status === 'error') return quiet('Sin estado: el gateway no respondió.')
  const st = status.data
  return (
    <div className="grid gap-1">
      <ul className="grid gap-1">
        {st.chokepoints.map((c) => {
          const s = c.status?.state ?? 'sin_datos'
          return (
            <li
              key={c.chokepoint_id}
              data-chokepoint-state={s}
              className="flex items-center justify-between gap-2 text-[12.5px]"
            >
              <span className="min-w-0 truncate font-semibold">{c.name}</span>
              <span className="inline-flex shrink-0 items-center gap-1.5">
                <span
                  aria-hidden
                  className="size-2 rounded-full"
                  style={{ background: STATE_STYLE[s].color }}
                />
                {STATE_STYLE[s].label}
              </span>
            </li>
          )
        })}
      </ul>
      <p className="text-[11px] text-muted-foreground">
        Según el AIS ({st.source}) al {dateTimeUtc(st.as_of)}.
      </p>
    </div>
  )
}

function TensionTile() {
  const remote = useTension()
  if (remote.status === 'loading') return quiet('Pidiendo el índice al motor…')
  if (remote.status === 'error') return quiet('Sin índice: el gateway no respondió.')
  return (
    <div className="grid gap-1">
      <TensionList data={remote.data} compact />
      <p className="text-[11px] text-muted-foreground">
        ITC 0–100 al {dateTimeUtc(remote.data.as_of)}: descriptivo, con incertidumbre, no una señal.
      </p>
    </div>
  )
}

function NewsTile() {
  const news = useNews()
  const calendar = useCalendar()
  const items = news.status === 'ok' ? news.data.items.slice(0, 5) : []
  const events =
    calendar.status === 'ok'
      ? [...calendar.data.economic_events]
          .sort((a, b) => a.scheduled_at.localeCompare(b.scheduled_at))
          .slice(0, 4)
      : []
  return (
    <div className="grid gap-3">
      {news.status === 'ok' ? (
        items.length ? (
          <ul className="grid gap-1.5">
            {items.map(({ item }) => (
              <li key={`${item.source}-${item.item_id}`} className="grid text-[12.5px]">
                <span className="line-clamp-2 font-semibold">{item.title}</span>
                <span className="text-[11px] text-muted-foreground">
                  {item.source} · publicada el {dateTimeUtc(item.published_at)}
                </span>
              </li>
            ))}
          </ul>
        ) : (
          quiet('Sin noticias guardadas.')
        )
      ) : (
        quiet(
          news.status === 'loading'
            ? 'Pidiendo las noticias…'
            : 'Sin noticias: el gateway no respondió.',
        )
      )}
      {events.length > 0 && (
        <ul className="grid gap-1 border-t border-border pt-2" aria-label="Próximos del calendario">
          {events.map((e) => (
            <li key={`${e.source}-${e.event}-${e.scheduled_at}`} className="text-[12px]">
              <span className="font-mono text-[11px] text-muted-foreground">
                {dateTimeUtc(e.scheduled_at)}
              </span>{' '}
              {e.event}
              {e.country ? ` · ${e.country}` : ''} · impacto {e.impact}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function RiskTile() {
  // el VIX llega con las capas de análisis de la vista de liquidez (cierre y régimen por vela)
  const view = useLiquidityView({ instrument: 'US100', timeframe: '1d', source: 'auto' })
  const vix =
    view.status === 'ok'
      ? ([...(view.data.analysis?.vix ?? [])].reverse().find((v) => v !== null) ?? null)
      : null
  return (
    <dl className="grid grid-cols-2 gap-3">
      <div className="grid gap-0.5">
        <dt className="text-[11px] font-semibold text-muted-foreground">VIX</dt>
        <dd className="font-mono text-[22px] font-bold tabular-nums">
          {vix ? decimal(vix.close, 2) : '—'}
        </dd>
        <dd className="text-[11px] text-muted-foreground">
          {vix
            ? `régimen ${VIX_LABEL[vix.regime]} · último cierre diario`
            : view.status === 'loading'
              ? 'Pidiendo al motor…'
              : 'Sin dato del motor.'}
        </dd>
      </div>
      <div className="grid gap-0.5">
        <dt className="text-[11px] font-semibold text-muted-foreground">US10Y</dt>
        <dd className="font-mono text-[22px] font-bold text-muted-foreground">—</dd>
        <dd className="text-[11px] text-muted-foreground">
          El gateway todavía no sirve el rendimiento del bono a 10 años.
        </dd>
      </div>
    </dl>
  )
}

function BriefTile() {
  const brief = useBrief()
  if (brief.status === 'loading') return quiet('Pidiendo el brief…')
  if (brief.status === 'error') return quiet('Sin brief guardado todavía.')
  const b = brief.data
  // Las citas [n] se ven en la vista Brief; acá solo el primer párrafo, sin ellas.
  const first = (briefParagraphs(b.text)[0] ?? '').replace(/\s*\[\d{1,3}\]/g, '')
  return (
    <div className="grid gap-1.5">
      <p className="line-clamp-6 text-[12.5px] leading-snug">{first}</p>
      <p className="text-[11px] text-muted-foreground">
        Brief del {b.brief_date} · {b.generator === 'llm' ? 'modelo local' : 'plantilla'} ·{' '}
        <a href="#brief" className="underline underline-offset-2">
          ver con sus fuentes
        </a>
      </p>
    </div>
  )
}

function AlertsTile() {
  const alerts = useTradingViewAlerts()
  if (alerts.status === 'loading') return quiet('Pidiendo las alertas…')
  if (alerts.status === 'error') return quiet('Sin alertas: el gateway no respondió.')
  if (alerts.data.length === 0) return quiet('Sin alertas recibidas.')
  return (
    <div className="grid gap-1">
      <ul className="grid gap-1.5">
        {alerts.data.slice(0, 5).map((a) => (
          <li key={a.seq} className="grid text-[12.5px]">
            <span className="font-semibold">
              {[a.ticker, a.interval, a.price].filter(Boolean).join(' · ') || 'Alerta'}
            </span>
            <span className="line-clamp-2 text-muted-foreground">{a.message}</span>
            <span className="text-[11px] text-muted-foreground">
              recibida el {dateTimeUtc(a.received_at)}
            </span>
          </li>
        ))}
      </ul>
      <p className="text-[11px] text-muted-foreground">
        Solo informativas: el motor no las usa para decidir.
      </p>
    </div>
  )
}
