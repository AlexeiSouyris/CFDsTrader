/**
 * ¿Y si…? (#1041): elegís un shock y ves cómo reaccionaron US100, US500, DE40, crudo y oro en los
 * episodios pasados (percentiles con su n, solo antes del fuera de muestra), y qué les pasaría a
 * tus posiciones paper si se repitiera, pasado por el riesgo del motor. Todo lo calcula el motor;
 * la UI solo muestra. No es un pronóstico ni un consejo, y no envía órdenes.
 */
import { useEffect, useState } from 'react'

import { GatewayError } from '@/lib/paper-api'
import { cn } from '@/lib/utils'
import {
  es,
  fetchImpact,
  fetchWhatIf,
  horizonLabel,
  type WhatIfImpact,
  type WhatIfReport,
} from '@/lib/whatif-api'

const errorText = (e: unknown) =>
  e instanceof GatewayError
    ? e.status === 503
      ? `El motor todavía no tiene el dato: ${e.message}`
      : `El gateway respondió ${e.status}. ${e.message}`.trim()
    : e instanceof Error
      ? e.message
      : String(e)

const NAMES: Record<string, string> = {
  US100: 'Nasdaq 100',
  US500: 'S&P 500',
  DE40: 'DAX 40',
  CL: 'Crudo WTI',
  XAUUSD: 'Oro',
}

export function WhatIfView() {
  const [report, setReport] = useState<WhatIfReport | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [shockId, setShockId] = useState<string | null>(null)
  const [horizon, setHorizon] = useState<number | null>(null)
  const [impact, setImpact] = useState<WhatIfImpact | null>(null)
  const [impactError, setImpactError] = useState<string | null>(null)

  useEffect(() => {
    const ctrl = new AbortController()
    fetchWhatIf(ctrl.signal).then(
      (r) => {
        setReport(r)
        setShockId(r.shocks[0]?.id ?? null)
        setHorizon(r.horizons.includes(5) ? 5 : (r.horizons[0] ?? null))
      },
      (e: unknown) => {
        if (!ctrl.signal.aborted) setError(errorText(e))
      },
    )
    return () => ctrl.abort()
  }, [])

  const shock = report?.shocks.find((s) => s.id === shockId)

  return (
    <div className="grid min-w-0 gap-3">
      <p className="panel rounded-section px-2.5 py-2 text-[12.5px] text-muted-foreground">
        Elegí un shock y mirá cómo reaccionaron los mercados en los episodios parecidos del pasado.
        Es una distribución de casos históricos con su cantidad (n): no dice qué va a pasar. El
        efecto en tus posiciones es de la simulación (paper) y lo calcula el módulo de riesgo. No es
        consejo de inversión.
      </p>
      {error && (
        <p role="alert" className="panel rounded-section px-2.5 py-2 text-[12.5px]">
          {error}
        </p>
      )}
      {!report && !error && <p role="status">Pidiendo los episodios al motor…</p>}
      {report && (
        <>
          <div className="panel rounded-section flex flex-wrap items-end gap-3 px-2.5 py-2 text-[12.5px]">
            <label className="grid gap-0.5">
              <span className="font-semibold">Shock</span>
              <select
                value={shockId ?? ''}
                onChange={(e) => {
                  setShockId(e.target.value)
                  setImpact(null)
                }}
                className="min-h-9 rounded border border-border bg-transparent px-1"
              >
                {report.shocks.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="grid gap-0.5">
              <span className="font-semibold">Horizonte</span>
              <select
                value={horizon ?? ''}
                onChange={(e) => {
                  setHorizon(Number(e.target.value))
                  setImpact(null)
                }}
                className="min-h-9 rounded border border-border bg-transparent px-1"
              >
                {report.horizons.map((h) => (
                  <option key={h} value={h}>
                    {horizonLabel(h)}
                  </option>
                ))}
              </select>
            </label>
            <p className="text-[12px] text-muted-foreground">
              Informe del {report.computed_at.slice(0, 10)} · solo datos antes del fuera de muestra
            </p>
          </div>
          {shock && horizon !== null && (
            <section aria-label="Reacciones" className="panel rounded-section px-2.5 py-2">
              <h2 className="text-[13px] font-semibold">
                {shock.label}: {shock.episodes.length} episodios
              </h2>
              <table className="mt-1 w-full text-[12px]">
                <thead>
                  <tr className="text-left">
                    <th className="py-1 pr-2">Mercado</th>
                    <th className="py-1 pr-2">n</th>
                    {report.percentiles.map((p) => (
                      <th key={p} className="py-1 pr-2">
                        p{p}
                      </th>
                    ))}
                    <th className="py-1 pr-2">Subió</th>
                  </tr>
                </thead>
                <tbody>
                  {shock.targets.map((t) => {
                    const h = t.horizons.find((x) => x.horizon === horizon)
                    const byP = new Map(h?.percentiles.map((x) => [x.p, x.move_pct]))
                    return (
                      <tr
                        key={t.instrument_id}
                        className={cn(h?.insufficient && 'text-muted-foreground')}
                      >
                        <td className="py-1 pr-2">{NAMES[t.instrument_id] ?? t.instrument_id}</td>
                        <td className="py-1 pr-2">
                          {h?.n ?? 0}
                          {h?.insufficient && ' · datos insuficientes'}
                        </td>
                        {report.percentiles.map((p) => (
                          <td key={p} className="py-1 pr-2">
                            {byP.has(p) ? `${es(byP.get(p) ?? null)} %` : '—'}
                          </td>
                        ))}
                        <td className="py-1 pr-2">
                          {h?.positive_pct ? `${es(h.positive_pct)} %` : '—'}
                        </td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
              <p className="mt-1 text-[11.5px] text-muted-foreground">
                Movimiento acumulado desde el último cierre antes del shock. Con menos de{' '}
                {report.min_episodes} episodios, el resultado es muy incierto.
              </p>
              <details className="mt-1 text-[12px]">
                <summary className="cursor-pointer">Fechas de los episodios</summary>
                <p className="mt-1">
                  {shock.episodes
                    .map((e) => `${e.day} (${es(e.value)}${shock.unit === 'bp' ? ' pb' : ' %'})`)
                    .join(' · ') || 'ninguno'}
                </p>
              </details>
            </section>
          )}
          {shock && horizon !== null && (
            <section
              aria-label="Tus posiciones paper"
              className="panel rounded-section grid gap-1 px-2.5 py-2"
            >
              <h2 className="text-[13px] font-semibold">Tus posiciones paper</h2>
              <button
                type="button"
                onClick={() => {
                  setImpactError(null)
                  fetchImpact(shock.id, horizon).then(setImpact, (e: unknown) =>
                    setImpactError(errorText(e)),
                  )
                }}
                className="panel min-h-9 w-fit rounded-section px-3 text-[12.5px] font-semibold hover:bg-surface"
              >
                Calcular el efecto con el riesgo del motor
              </button>
              {impactError && (
                <p role="alert" className="text-[12.5px]">
                  {impactError}
                </p>
              )}
              {impact && <Impact impact={impact} />}
            </section>
          )}
        </>
      )}
    </div>
  )
}

function Impact({ impact }: { impact: WhatIfImpact }) {
  if (impact.positions.length === 0)
    return <p className="text-[12.5px]">No tenés posiciones paper abiertas.</p>
  return (
    <div className="grid gap-2 text-[12px]">
      <table className="w-full">
        <thead>
          <tr className="text-left">
            <th className="py-1 pr-2">Percentil</th>
            <th className="py-1 pr-2">P/L sin stops</th>
            <th className="py-1 pr-2">P/L con stops</th>
            <th className="py-1 pr-2">Pérdida del día</th>
            <th className="py-1 pr-2">Margen</th>
          </tr>
        </thead>
        <tbody>
          {impact.totals.map((t) => (
            <tr key={t.p} className={cn(t.breaches_daily_loss && 'font-semibold')}>
              <td className="py-1 pr-2">p{t.p}</td>
              <td className="py-1 pr-2">{es(t.pl_change)}</td>
              <td className="py-1 pr-2">{es(t.pl_change_with_stops)}</td>
              <td className="py-1 pr-2">
                {es(t.daily_loss_after_pct)} % de {es(impact.max_daily_loss_pct)} %
                {t.breaches_daily_loss && ' · supera el límite diario'}
              </td>
              <td className="py-1 pr-2">{es(t.margin)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <ul className="grid gap-0.5">
        {impact.positions.map((p) => (
          <li key={p.position_id}>
            {p.instrument_id} {p.side === 'long' ? 'largo' : 'corto'} · stop a{' '}
            {es(p.stop_distance_pct)} % ·{' '}
            {p.n === null
              ? 'sin episodios calculados para este instrumento: no suma'
              : `${p.n} episodios${p.insufficient ? ' (insuficientes)' : ''}${
                  p.scenarios.some((s) => s.stop_crossed) ? ' · algún percentil cruza el stop' : ''
                }`}
          </li>
        ))}
      </ul>
      <p className="text-[11.5px] text-muted-foreground">
        Los totales suman cada posición en el mismo percentil: en un episodio real no se mueven
        todas en su percentil a la vez. «Con stops» supone que el stop se ejecuta en su precio; un
        gap puede saltarlo. Valuado al {impact.as_of.slice(0, 16).replace('T', ' ')} UTC.
      </p>
    </div>
  )
}
