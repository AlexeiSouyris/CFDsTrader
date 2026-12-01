/**
 * Buques de energía y pasos estrechos en el globo (#903, #999, #1016, #1035). Todo es dato del
 * motor, tal cual:
 * - buques AIS de todas las categorías con su categoría estimada (`/api/v1/ais/vessels`), su
 *   trayecto guardado, su puerto de origen inferido y la ruta estimada al destino declarado
 *   (`/api/v1/ais/track`), marcados como tales;
 * - el estado de cada paso según el AIS frente a su propia línea base, la frescura de la fuente y
 *   los puertos (`/api/v1/ais/status`); aviso opcional del navegador si un paso cambia de estado;
 * - los tránsitos diarios de IMF PortWatch y el conflicto de GDELT (`/api/v1/chokepoints`);
 * - capa opcional de calor con la presencia diaria de Global Fishing Watch por celda
 *   (`/api/v1/chokepoints/presence`, #1107), con su atraso y su atribución;
 * - el Índice de Tensión de Chokepoints del motor (`/api/v1/chokepoints/tension`, #1119), con la
 *   opción de colorear los pasos del globo por su banda;
 * - los huecos de AIS de buques tanque en zonas de transbordo (`/api/v1/ais/dark-fleet`, #1120),
 *   en lista y como capa opcional del globo.
 * La UI no calcula nada de trading. Es contexto con incertidumbre, no una señal.
 */
import { Bell, BellOff, EyeOff, Flame, Gauge, Route } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'

import {
  AisGlobe,
  type GlobeChokepoint,
  type GlobeGap,
  type GlobePresence,
} from '@/components/ui/ais-globe/ais-globe'
import { Alerts, Legend, ShipCard } from '@/components/ui/ais-globe/panels'
import { TensionPanel } from '@/components/ui/chokepoint-tension'
import { DarkFleetPanel } from '@/components/ui/dark-fleet-panel'
import { FILTERS, STATE_STYLE, styleOf, type Filter } from '@/components/ui/ais-globe/styles'
import { fetchAisTrack, useAisStatus, useAisVessels, useDarkFleet } from '@/lib/ais-api'
import type { AisVessel, ChokepointState, GatewayAisTrack } from '@/lib/ais-contracts'
import { useChokepoints, usePresence, useTension } from '@/lib/chokepoints-api'
import type { ChokepointData, GatewayChokepoints } from '@/lib/chokepoints-contracts'
import { dateTimeUtc, dateUtc, decimal } from '@/lib/format'
import { bandColor, bandLabel } from '@/lib/tension-style'
import { CHOKEPOINT_EVENT, clearFocusedChokepoint, focusedChokepoint } from '@/lib/terminal-focus'
import { cn } from '@/lib/utils'

const FILTER_KEY = 'cfds.energy.ais.filters'
const ALL_KEY = 'cfds.energy.ais.all-routes'
const NOTIFY_KEY = 'cfds.energy.ais.notify'
const PRESENCE_KEY = 'cfds.energy.ais.gfw-presence'
const TENSION_KEY = 'cfds.energy.ais.color-by-tension'
const GAPS_KEY = 'cfds.energy.ais.dark-fleet'
/** Con "rutas de todos", como mucho tantos trayectos (los primeros de la lista filtrada). */
const ALL_LIMIT = 40

const int = (n: number) => decimal(String(n))
const day = (d: string) => dateUtc(`${d}T00:00:00Z`)
const lastDay = (c: ChokepointData) => (c.days.length > 0 ? c.days[c.days.length - 1] : null)

/** Dónde están los pasos (geografía, no datos), para cuando el gateway no responde. */
const FALLBACK: readonly GlobeChokepoint[] = [
  { id: 'chokepoint6', name: 'Estrecho de Ormuz', lon: 56.4, lat: 26.6, state: 'sin_datos' },
  { id: 'chokepoint4', name: 'Bab el-Mandeb', lon: 43.4, lat: 12.6, state: 'sin_datos' },
  { id: 'chokepoint1', name: 'Canal de Suez', lon: 32.4, lat: 30.4, state: 'sin_datos' },
  { id: 'chokepoint5', name: 'Estrecho de Malaca', lon: 101.4, lat: 2.6, state: 'sin_datos' },
  { id: 'chokepoint2', name: 'Canal de Panamá', lon: -79.7, lat: 9.1, state: 'sin_datos' },
  { id: 'chokepoint3', name: 'Bósforo', lon: 29.05, lat: 41.1, state: 'sin_datos' },
  { id: 'chokepoint7', name: 'Cabo de Buena Esperanza', lon: 18.5, lat: -34.4, state: 'sin_datos' },
  { id: 'chokepoint9', name: 'Estrecho de Dover', lon: 1.45, lat: 51.0, state: 'sin_datos' },
]

function load<T>(key: string, fallback: T, ok: (v: unknown) => v is T): T {
  try {
    const raw = JSON.parse(localStorage.getItem(key) ?? 'null') as unknown
    return ok(raw) ? raw : fallback
  } catch {
    return fallback
  }
}
function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Sin almacenamiento (modo privado): se pierde al recargar, nada más.
  }
}
const isFilterList = (v: unknown): v is Filter[] =>
  Array.isArray(v) && v.every((x) => (FILTERS as readonly unknown[]).includes(x))
const isBool = (v: unknown): v is boolean => typeof v === 'boolean'

const filterOf = (v: AisVessel): Filter => v.category ?? 'unclassified'

function useNow(every = 30_000): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), every)
    return () => clearInterval(t)
  }, [every])
  return now
}

function Rows({
  data,
  states,
}: {
  data: GatewayChokepoints | null
  states: Map<string, ChokepointState>
}) {
  const list = data
    ? data.chokepoints.map((c) => ({ id: c.chokepoint_id, name: c.name, c }))
    : FALLBACK.map((c) => ({ id: c.id, name: c.name, c: null }))
  return list.map(({ id, name, c }) => {
    const d = c ? lastDay(c) : null
    const st = states.get(id) ?? 'sin_datos'
    return (
      <tr key={id} data-chokepoint={name}>
        <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
          {name}
        </th>
        <td className="py-1.5 pr-2 text-right">
          <span className="inline-flex items-center gap-1.5">
            <span
              aria-hidden
              className="size-2 rounded-full"
              style={{ background: STATE_STYLE[st].color }}
            />
            {STATE_STYLE[st].label}
          </span>
        </td>
        {d ? (
          <td className="py-1.5 pr-2 text-right" data-has-data>
            {int(d.n_tanker)}
            <span className="block text-[11px] text-muted-foreground">
              el {day(d.date)} · leído el {dateTimeUtc(d.available_at)}
            </span>
          </td>
        ) : (
          <td className="py-1.5 pr-2 text-right text-muted-foreground">sin datos</td>
        )}
        {c?.conflict ? (
          <td className="py-1.5 text-right" data-has-data>
            {int(c.conflict.n_events)}
            <span className="block text-[11px] text-muted-foreground">
              {c.conflict.window_days} días al {dateTimeUtc(c.conflict.computed_at)}
            </span>
          </td>
        ) : (
          <td className="py-1.5 text-right text-muted-foreground">sin datos</td>
        )}
      </tr>
    )
  })
}

export function EnergyRoutes({ motion }: { motion?: 'full' | 'reduced' }) {
  const now = useNow()
  const remote = useChokepoints()
  const data = remote.status === 'ok' ? remote.data : null
  const ships = useAisVessels()
  const status = useAisStatus()
  const st = status.status === 'ok' ? status.data : null

  const [enabled, setEnabled] = useState<Set<Filter>>(
    () => new Set(load(FILTER_KEY, [...FILTERS], isFilterList)),
  )
  const [allRoutes, setAllRoutes] = useState(() => load(ALL_KEY, false, isBool))
  const [notify, setNotify] = useState(() => load(NOTIFY_KEY, false, isBool))
  const [heat, setHeat] = useState(() => load(PRESENCE_KEY, false, isBool))
  const [byTension, setByTension] = useState(() => load(TENSION_KEY, false, isBool))
  const tensionRemote = useTension()
  const tension = tensionRemote.status === 'ok' ? tensionRemote.data : null
  const [showGaps, setShowGaps] = useState(() => load(GAPS_KEY, false, isBool))
  const darkRemote = useDarkFleet()
  const dark = darkRemote.status === 'ok' ? darkRemote.data : null
  const gaps: GlobeGap[] | null = useMemo(
    () =>
      showGaps && dark
        ? dark.gaps.map((g) => ({
            id: `${g.mmsi}-${g.last_seen.at}`,
            name: g.name ?? `MMSI ${g.mmsi}`,
            note: `hueco de AIS de ${decimal(g.hours.toFixed(1))} h (no prueba un apagado intencional)`,
            from: { lat: g.last_seen.lat, lon: g.last_seen.lon },
            to: { lat: g.reappeared.lat, lon: g.reappeared.lon },
          }))
        : null,
    [showGaps, dark],
  )
  const presenceRemote = usePresence(heat)
  const presenceData = heat && presenceRemote.status === 'ok' ? presenceRemote.data : null
  const presenceDay = presenceData?.chokepoints.find((c) => c.date)?.date ?? null
  const presence: GlobePresence | null = useMemo(
    () =>
      presenceData
        ? {
            cells: presenceData.chokepoints.flatMap((c) => c.cells),
            cellDeg: presenceData.cell_deg,
            hoursMax: presenceData.hours_max,
          }
        : null,
    [presenceData],
  )
  const [selected, setSelected] = useState<string | null>(null)
  const [tracks, setTracks] = useState<Map<string, GatewayAisTrack>>(() => new Map())
  const [trackErrors, setTrackErrors] = useState<ReadonlySet<string>>(() => new Set())
  // Paso pedido por la paleta (`ORMUZ`…, #1114): pendiente al montar o evento si ya estaba abierta.
  const [gateFocus, setGateFocus] = useState<{ id: string; seq: number } | null>(() => {
    const id = focusedChokepoint()
    return id ? { id, seq: 0 } : null
  })
  useEffect(() => {
    clearFocusedChokepoint()
    const on = (e: Event) => {
      const id = (e as CustomEvent<string>).detail
      clearFocusedChokepoint()
      setGateFocus((f) => ({ id, seq: (f?.seq ?? 0) + 1 }))
    }
    window.addEventListener(CHOKEPOINT_EVENT, on)
    return () => window.removeEventListener(CHOKEPOINT_EVENT, on)
  }, [])

  const all = useMemo(() => (ships.status === 'ok' ? ships.data.vessels : []), [ships])
  const vessels = useMemo(() => all.filter((v) => enabled.has(filterOf(v))), [all, enabled])
  const counts = useMemo(() => {
    const c = Object.fromEntries(FILTERS.map((f) => [f, 0])) as Record<Filter, number>
    for (const v of all) c[filterOf(v)] += 1
    return c
  }, [all])
  const chosen = all.find((v) => v.mmsi === selected) ?? null

  const states = useMemo(() => {
    const m = new Map<string, ChokepointState>()
    for (const c of st?.chokepoints ?? []) m.set(c.chokepoint_id, c.status?.state ?? 'sin_datos')
    return m
  }, [st])
  const gates: GlobeChokepoint[] = useMemo(() => {
    const base: GlobeChokepoint[] = st
      ? st.chokepoints.map((c) => ({
          id: c.chokepoint_id,
          name: c.name,
          lat: c.lat,
          lon: c.lon,
          state: c.status?.state ?? 'sin_datos',
        }))
      : [...FALLBACK]
    if (!byTension) return base
    // Color por la banda del ITC que manda el motor; sin índice, gris.
    return base.map((g) => {
      const t = tension?.chokepoints.find((c) => c.chokepoint_id === g.id)
      const band = t?.band ?? 'sin_datos'
      return {
        ...g,
        color: bandColor(tension, band),
        note: `ITC: ${t?.score == null ? '—' : decimal(String(t.score))} (${bandLabel(band)})`,
      }
    })
  }, [st, byTension, tension])

  const toggle = (f: Filter) => {
    const next = new Set(enabled)
    if (next.has(f)) next.delete(f)
    else next.add(f)
    setEnabled(next)
    save(FILTER_KEY, [...next])
  }
  const setAll = (on: boolean) => {
    const next = new Set<Filter>(on ? FILTERS : [])
    setEnabled(next)
    save(FILTER_KEY, [...next])
  }

  // Trayecto del buque elegido.
  useEffect(() => {
    if (!selected) return
    const ctl = new AbortController()
    fetchAisTrack(selected, ctl.signal)
      .then((t) => {
        setTracks((m) => new Map(m).set(selected, t))
        setTrackErrors((e) => new Set([...e].filter((x) => x !== selected)))
      })
      .catch(() => {
        if (!ctl.signal.aborted) setTrackErrors((e) => new Set(e).add(selected))
      })
    return () => ctl.abort()
  }, [selected])

  // Rutas de todos (los primeros ALL_LIMIT filtrados), de a cuatro pedidos.
  const fetched = useRef(new Map<string, number>())
  useEffect(() => {
    if (!allRoutes) return
    const ctl = new AbortController()
    const todo = vessels
      .slice(0, ALL_LIMIT)
      .map((v) => v.mmsi)
      .filter((m) => Date.now() - (fetched.current.get(m) ?? 0) > 5 * 60_000)
    const run = async () => {
      while (todo.length && !ctl.signal.aborted) {
        const batch = todo.splice(0, 4)
        const got = await Promise.allSettled(batch.map((m) => fetchAisTrack(m, ctl.signal)))
        if (ctl.signal.aborted) return
        setTracks((prev) => {
          const next = new Map(prev)
          got.forEach((g, i) => {
            if (g.status === 'fulfilled') {
              next.set(batch[i], g.value)
              fetched.current.set(batch[i], Date.now())
            }
          })
          return next
        })
      }
    }
    void run()
    return () => ctl.abort()
  }, [allRoutes, vessels])

  const shown = useMemo(() => {
    const m = new Map<string, GatewayAisTrack>()
    const visible = new Set(vessels.map((v) => v.mmsi))
    for (const [k, t] of tracks) if ((allRoutes && visible.has(k)) || k === selected) m.set(k, t)
    return m
  }, [tracks, allRoutes, vessels, selected])

  // Aviso del navegador cuando un paso cambia de estado (solo si se pidió).
  const prevStates = useRef<Map<string, ChokepointState> | null>(null)
  useEffect(() => {
    if (!st) return
    const prev = prevStates.current
    prevStates.current = states
    if (
      !prev ||
      !notify ||
      typeof Notification === 'undefined' ||
      Notification.permission !== 'granted'
    )
      return
    for (const c of st.chokepoints) {
      const before = prev.get(c.chokepoint_id)
      const after = c.status?.state
      if (!before || !after || before === after || after === 'sin_datos' || before === 'sin_datos')
        continue
      try {
        new Notification(`${c.name}: ${STATE_STYLE[after].label} según AIS`, {
          body: `Antes: ${STATE_STYLE[before].label}. ${c.status?.n_recent ?? 0} buques en ${c.status?.window_hours ?? 0} h. Estimación con incertidumbre, no una confirmación.`,
          tag: `cfds-ais-${c.chokepoint_id}`,
        })
      } catch {
        // Navegadores que no dejan crear avisos desde la página: se ve en el aviso de arriba.
      }
    }
  }, [st, states, notify])

  const askNotify = async () => {
    if (notify) {
      setNotify(false)
      save(NOTIFY_KEY, false)
      return
    }
    if (typeof Notification === 'undefined') return
    const p =
      Notification.permission === 'granted' ? 'granted' : await Notification.requestPermission()
    const on = p === 'granted'
    setNotify(on)
    save(NOTIFY_KEY, on)
  }
  const canNotify = typeof Notification !== 'undefined'

  const chip = (on: boolean) =>
    cn(
      'inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-[11.5px] font-semibold transition-colors',
      on
        ? 'border-primary text-foreground'
        : 'border-border text-muted-foreground hover:text-foreground',
    )

  return (
    <section aria-labelledby="energy-routes-title" className="grid gap-3" data-energy-routes>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3
          id="energy-routes-title"
          className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
        >
          Buques de energía y pasos estrechos
        </h3>
        <div className="flex flex-wrap gap-1">
          <button
            type="button"
            aria-pressed={allRoutes}
            className={chip(allRoutes)}
            onClick={() => (setAllRoutes(!allRoutes), save(ALL_KEY, !allRoutes))}
          >
            <Route className="size-3.5" aria-hidden /> Rutas de todos
          </button>
          <button
            type="button"
            aria-pressed={heat}
            className={chip(heat)}
            onClick={() => (setHeat(!heat), save(PRESENCE_KEY, !heat))}
          >
            <Flame className="size-3.5" aria-hidden /> Presencia GFW, atraso 3–4 días
          </button>
          <button
            type="button"
            aria-pressed={byTension}
            className={chip(byTension)}
            onClick={() => (setByTension(!byTension), save(TENSION_KEY, !byTension))}
          >
            <Gauge className="size-3.5" aria-hidden /> Color de pasos por ITC
          </button>
          <button
            type="button"
            aria-pressed={showGaps}
            className={chip(showGaps)}
            onClick={() => (setShowGaps(!showGaps), save(GAPS_KEY, !showGaps))}
          >
            <EyeOff className="size-3.5" aria-hidden /> Huecos de AIS (STS)
          </button>
          {canNotify && (
            <button
              type="button"
              aria-pressed={notify}
              className={chip(notify)}
              onClick={() => void askNotify()}
            >
              {notify ? (
                <Bell className="size-3.5" aria-hidden />
              ) : (
                <BellOff className="size-3.5" aria-hidden />
              )}
              Avisarme si cambia un paso
            </button>
          )}
        </div>
      </div>
      {st ? (
        <Alerts status={st} now={now} />
      ) : (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          {status.status === 'loading'
            ? 'Pidiendo el estado del AIS al gateway…'
            : 'Sin conexión con el gateway: el estado de los pasos y los puertos no están.'}
        </p>
      )}
      <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_22rem]">
        <div className="grid gap-2">
          <AisGlobe
            vessels={vessels}
            ports={st?.ports ?? []}
            chokepoints={gates}
            tracks={shown}
            selected={selected}
            onSelect={setSelected}
            now={now}
            presence={presence}
            gaps={gaps}
            motion={motion}
            focus={gateFocus}
            label={`Globo con los buques AIS por categoría, los puertos y los pasos estrechos coloreados por ${byTension ? 'su índice de tensión' : 'su estado'}`}
            className="max-h-[44rem]"
          />
          <p className="sr-only" aria-live="polite">
            {ships.status === 'ok'
              ? `${vessels.length} buques marcados en el globo de ${all.length} recibidos.`
              : 'Sin buques: no hay conexión con el gateway.'}
          </p>
          <Legend counts={counts} enabled={enabled} onToggle={toggle} onAll={setAll} />
          {heat && (
            <p className="text-[11.5px] text-muted-foreground" data-gfw-presence>
              {presenceData ? (
                <>
                  Calor: horas de presencia de buques de carga por celda de {presenceData.cell_deg}°
                  del último día con datos{presenceDay ? ` (${day(presenceDay)})` : ''},{' '}
                  {presenceData.source.delay}. Es contexto atrasado, no una señal.{' '}
                  <a
                    href={presenceData.source.url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="underline underline-offset-2 hover:text-foreground"
                  >
                    {presenceData.source.citation}
                  </a>{' '}
                  ({presenceData.source.license}, uso no comercial).
                </>
              ) : presenceRemote.status === 'loading' ? (
                'Pidiendo la presencia de Global Fishing Watch al gateway…'
              ) : (
                'Sin presencia de Global Fishing Watch: el gateway no respondió.'
              )}
            </p>
          )}
        </div>
        <div className="grid gap-3">
          <label className="grid gap-1 text-[11.5px] text-muted-foreground">
            Elegir buque
            <select
              className="rounded-md border border-border bg-card px-2 py-1.5 text-[12.5px] text-foreground"
              value={selected ?? ''}
              onChange={(e) => setSelected(e.target.value || null)}
            >
              <option value="">— ninguno —</option>
              {[...vessels]
                .sort((a, b) => (a.name ?? a.mmsi).localeCompare(b.name ?? b.mmsi))
                .map((v) => (
                  <option key={v.mmsi} value={v.mmsi}>
                    {v.name ?? `MMSI ${v.mmsi}`} · {styleOf(filterOf(v)).short}
                  </option>
                ))}
            </select>
          </label>
          {chosen ? (
            <ShipCard
              v={chosen}
              track={tracks.get(chosen.mmsi) ?? null}
              trackState={
                trackErrors.has(chosen.mmsi) ? 'error' : tracks.has(chosen.mmsi) ? 'ok' : 'loading'
              }
              now={now}
              onClose={() => setSelected(null)}
            />
          ) : (
            <p className="rounded-lg border border-dashed border-border p-3 text-[12px] text-muted-foreground">
              Tocá un buque en el globo (o elegilo arriba) para ver de dónde viene, a dónde dice que
              va, su ruta y sus datos.
            </p>
          )}
          <div className="overflow-x-auto">
            <table className="w-full min-w-[22rem] text-[12px] tabular-nums">
              <caption className="sr-only">Pasos estrechos de energía y sus datos</caption>
              <thead>
                <tr className="text-left text-[11px] text-muted-foreground">
                  <th scope="col" className="py-1 pr-2 font-semibold">
                    Paso
                  </th>
                  <th scope="col" className="py-1 pr-2 text-right font-semibold">
                    Estado AIS
                    <span className="block font-normal">vs. su línea base</span>
                  </th>
                  <th scope="col" className="py-1 pr-2 text-right font-semibold">
                    Tanques/día
                    <span className="block font-normal">PortWatch</span>
                  </th>
                  <th scope="col" className="py-1 text-right font-semibold">
                    Conflicto
                    <span className="block font-normal">GDELT</span>
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                <Rows data={data} states={states} />
              </tbody>
            </table>
          </div>
        </div>
      </div>
      <TensionPanel />
      <DarkFleetPanel data={dark} state={darkRemote.status} />
      <p className="text-[11px] text-muted-foreground">
        La categoría de cada buque es una estimación (tipo AIS, medidas y, para desempatar, el
        nombre), con su confianza. El estado de cada paso compara los buques en movimiento de las
        últimas horas con los mismos horarios de días anteriores: el AIS tiene huecos y no ve buques
        con el equipo apagado, así que es contexto con incertidumbre, no una señal de compra o
        venta. PortWatch se publica los martes con atraso; GDELT cuenta por país ribereño.
        {ships.status === 'ok'
          ? ` Buques: ${all.length} vistos en los últimos ${ships.data.window_minutes} minutos (al ${dateTimeUtc(ships.data.as_of, now)}).`
          : ' Buques: sin conexión con el gateway.'}
        {data
          ? ` Fuentes: ${data.sources.transits}; ${data.sources.conflict}; AISStream.io.`
          : ' Fuente de buques: AISStream.io.'}
      </p>
    </section>
  )
}
