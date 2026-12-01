/**
 * Examen de crisis (#1040): el alumno revive un evento real con lo que se sabía en cada punto de
 * control (velas cerradas e información ya publicada) y reparte 100 % entre los tramos del
 * movimiento siguiente. El motor guarda el cursor y pone la nota de calibración (Brier y log
 * score contra repartir parejo); nunca se califica el P/L. La UI no calcula nada.
 */
import { useEffect, useState } from 'react'

import {
  bucketLabel,
  evenSplit,
  fetchCrisisCatalog,
  finishCrisis,
  openCrisis,
  sendForecast,
  type CrisisCatalog,
  type CrisisResult,
  type CrisisView as View,
  type CrisisBar,
} from '@/lib/crisis-api'
import { GatewayError } from '@/lib/paper-api'
import { cn } from '@/lib/utils'

const ERRORS: Record<number, string> = {
  503: 'El motor no puede armar este examen con los datos guardados.',
  404: 'La sesión ya no está en el gateway (se cierra la más vieja o se reinició). Empezá otra.',
  403: 'El gateway rechazó el pedido: falta el token local.',
}
const errorText = (e: unknown) =>
  e instanceof GatewayError
    ? `${ERRORS[e.status] ?? `El gateway respondió ${e.status}.`} ${e.message}`.trim()
    : e instanceof Error
      ? e.message
      : String(e)

const when = (iso: string) => `${iso.slice(0, 10)} ${iso.slice(11, 16)} UTC`
const comma = (s: string | null) => (s === null ? '—' : s.replace('-', '−').replace('.', ','))

export function CrisisView() {
  const [catalog, setCatalog] = useState<CrisisCatalog | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [view, setView] = useState<View | null>(null)
  const [result, setResult] = useState<CrisisResult | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    const ctrl = new AbortController()
    fetchCrisisCatalog(ctrl.signal).then(setCatalog, (e: unknown) => {
      if (!ctrl.signal.aborted) setError(errorText(e))
    })
    return () => ctrl.abort()
  }, [])

  const run = async (f: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    try {
      await f()
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="grid min-w-0 gap-3">
      <header className="panel rounded-section grid gap-1 px-2.5 py-2">
        <p className="text-[12.5px] text-muted-foreground">
          Reviví un evento real con lo que se sabía en cada momento y repartí probabilidades entre
          los movimientos posibles. Se mide qué tan calibradas son tus probabilidades, no si
          ganaste: el futuro es incierto y nadie lo sabe de antemano. Educativo, no es consejo de
          inversión.
        </p>
      </header>
      {error && (
        <p role="alert" className="panel rounded-section px-2.5 py-2 text-[12.5px]">
          {error}
        </p>
      )}
      {!catalog && !error && <p role="status">Pidiendo los exámenes al motor…</p>}
      {catalog && !view && !result && (
        <EventList
          catalog={catalog}
          busy={busy}
          onOpen={(id) => run(async () => setView(await openCrisis(id)))}
        />
      )}
      {view && !result && (
        <Session
          view={view}
          busy={busy}
          onSend={(probs) =>
            run(async () =>
              setView(
                await sendForecast(view.session_id, {
                  checkpoint_index: view.checkpoint_index,
                  forecasts: view.questions.map((q, i) => ({
                    question_id: q.id,
                    probabilities_pct: probs[i],
                  })),
                }),
              ),
            )
          }
          onFinish={() => run(async () => setResult(await finishCrisis(view.session_id)))}
        />
      )}
      {result && (
        <Result
          result={result}
          provisional={catalog?.pass.provisional ?? true}
          onBack={() => {
            setResult(null)
            setView(null)
          }}
        />
      )}
    </div>
  )
}

function EventList({
  catalog,
  busy,
  onOpen,
}: {
  catalog: CrisisCatalog
  busy: boolean
  onOpen: (id: string) => void
}) {
  return (
    <section aria-label="Eventos" className="grid gap-2">
      {catalog.events.map((e) => (
        <article key={e.id} className="panel rounded-section grid gap-1 px-2.5 py-2">
          <h2 className="text-[13px] font-semibold">{e.title}</h2>
          <p className="text-[12.5px] text-muted-foreground">{e.summary}</p>
          <p className="text-[12px] text-muted-foreground">
            {e.checkpoints} puntos de control ·{' '}
            {e.series.map((s) => `${s.instrument_id} ${s.timeframe}`).join(', ')}
          </p>
          {e.available ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => onOpen(e.id)}
              className="panel min-h-9 w-fit rounded-section px-3 text-[12.5px] font-semibold hover:bg-surface disabled:opacity-60"
            >
              Empezar
            </button>
          ) : (
            <p className="text-[12px]">No disponible: {e.reason}</p>
          )}
        </article>
      ))}
      <details className="panel rounded-section px-2.5 py-2 text-[12px]">
        <summary className="cursor-pointer font-semibold">Fuentes de información</summary>
        <ul className="mt-1 grid gap-0.5">
          {catalog.sources.map((s) => (
            <li key={s.id}>
              {s.name}
              {s.first_available_at && ` · desde ${s.first_available_at.slice(0, 10)}`}
              {s.note && <span className="text-muted-foreground"> · {s.note}</span>}
            </li>
          ))}
        </ul>
        <p className="mt-1 text-muted-foreground">
          Regla de aprobado: todas las preguntas respondidas y un Brier medio no peor que repartir
          parejo (habilidad ≥ {comma(catalog.pass.min_brier_skill)})
          {catalog.pass.provisional && ' · provisoria, a confirmar por el dueño'}.
        </p>
      </details>
    </section>
  )
}

function Session({
  view,
  busy,
  onSend,
  onFinish,
}: {
  view: View
  busy: boolean
  onSend: (probs: number[][]) => void
  onFinish: () => void
}) {
  const [probs, setProbs] = useState(() => view.questions.map((q) => evenSplit(q.buckets.length)))
  const [key, setKey] = useState(view.checkpoint_index)
  if (key !== view.checkpoint_index) {
    setKey(view.checkpoint_index)
    setProbs(view.questions.map((q) => evenSplit(q.buckets.length)))
  }
  const sums = probs.map((p) => p.reduce((a, b) => a + b, 0))
  const ready = sums.every((s) => s === 100)
  return (
    <section aria-label={view.title} className="grid gap-3">
      <div className="panel rounded-section px-2.5 py-2">
        <h2 className="text-[13px] font-semibold">{view.title}</h2>
        <p className="text-[12px] text-muted-foreground">
          {view.finished
            ? 'Respondiste todos los puntos de control.'
            : `Punto de control ${view.checkpoint_index + 1} de ${view.checkpoints} · ${when(view.at)}`}
        </p>
      </div>
      <div className="grid gap-2 md:grid-cols-2">
        {view.series.map((s) => (
          <Spark
            key={`${s.instrument_id}-${s.timeframe}`}
            label={`${s.instrument_id} ${s.timeframe}`}
            bars={s.bars}
          />
        ))}
      </div>
      <section aria-label="Lo que se sabía" className="panel rounded-section px-2.5 py-2">
        <h3 className="text-[12.5px] font-semibold">Lo que se sabía hasta este momento</h3>
        <ul className="mt-1 grid max-h-64 gap-0.5 overflow-y-auto text-[12px]">
          {view.info
            .slice()
            .reverse()
            .map((i, n) => (
              <li key={`${i.at}-${n}`} className={cn(i.source === 'briefing' && 'font-semibold')}>
                <span className="text-muted-foreground">{when(i.at)} · </span>
                {i.text}
                {i.value !== null && `: ${comma(i.value)}`}
              </li>
            ))}
        </ul>
        <p className="mt-1 text-[11.5px] text-muted-foreground">
          Los resúmenes del evento tienen una hora conservadora: pudieron saberse antes.
        </p>
      </section>
      {!view.finished &&
        view.questions.map((q, qi) => (
          <fieldset key={q.id} className="panel rounded-section grid gap-1 px-2.5 py-2">
            <legend className="text-[12.5px] font-semibold">
              {q.instrument_id}: ¿cuánto se mueve el cierre de la vela {q.timeframe} número{' '}
              {q.horizon_bars} desde ahora, contra el último cierre ({comma(q.base_close)})?
            </legend>
            {q.buckets.map((b, bi) => (
              <label key={bi} className="flex items-center gap-2 text-[12.5px]">
                <span className="w-32">{bucketLabel(b)}</span>
                <input
                  type="number"
                  min={0}
                  max={100}
                  step={1}
                  value={probs[qi][bi]}
                  onChange={(ev) => {
                    const v = Math.max(0, Math.min(100, Math.round(Number(ev.target.value) || 0)))
                    setProbs((all) =>
                      all.map((row, r) => (r === qi ? row.map((x, c) => (c === bi ? v : x)) : row)),
                    )
                  }}
                  className="w-16 rounded border border-border bg-transparent px-1"
                />
                <span aria-hidden="true">%</span>
              </label>
            ))}
            <p className={cn('text-[12px]', sums[qi] !== 100 && 'font-semibold')}>
              Suma: {sums[qi]} %{sums[qi] !== 100 && ' · tiene que sumar 100'}
            </p>
          </fieldset>
        ))}
      <div className="flex flex-wrap gap-2">
        {!view.finished && (
          <button
            type="button"
            disabled={busy || !ready}
            onClick={() => onSend(probs)}
            className="panel min-h-9 rounded-section px-3 text-[12.5px] font-semibold hover:bg-surface disabled:opacity-60"
          >
            Enviar y seguir
          </button>
        )}
        <button
          type="button"
          disabled={busy}
          onClick={onFinish}
          className="panel min-h-9 rounded-section px-3 text-[12.5px] hover:bg-surface disabled:opacity-60"
        >
          {view.finished ? 'Ver la nota' : 'Terminar ahora'}
        </button>
      </div>
    </section>
  )
}

/** Cierres de la serie como una línea; solo para mirar, sin escala de precio. */
function Spark({ label, bars }: { label: string; bars: CrisisBar[] }) {
  const closes = bars.map((b) => Number(b.close))
  const lo = Math.min(...closes)
  const hi = Math.max(...closes)
  const w = 300
  const h = 80
  const pts = closes
    .map((c, i) => {
      const x = closes.length > 1 ? (i / (closes.length - 1)) * w : 0
      const y = hi > lo ? h - ((c - lo) / (hi - lo)) * h : h / 2
      return `${x.toFixed(1)},${y.toFixed(1)}`
    })
    .join(' ')
  const last = bars[bars.length - 1]
  return (
    <figure className="panel rounded-section grid gap-1 px-2.5 py-2">
      <figcaption className="text-[12px]">
        <span className="font-semibold">{label}</span>
        {last && ` · último cierre ${comma(last.close)} (${when(last.end)})`}
      </figcaption>
      <svg
        viewBox={`0 0 ${w} ${h}`}
        role="img"
        aria-label={`Cierres de ${label}`}
        className="h-20 w-full"
      >
        <polyline points={pts} fill="none" stroke="currentColor" strokeWidth="1.2" />
      </svg>
    </figure>
  )
}

function Result({
  result,
  provisional,
  onBack,
}: {
  result: CrisisResult
  provisional: boolean
  onBack: () => void
}) {
  return (
    <section aria-label="Nota" className="grid gap-2">
      <div className="panel rounded-section grid gap-1 px-2.5 py-2">
        <h2 className="text-[13px] font-semibold">
          {result.passed ? 'Aprobado' : 'No aprobado'}
          {(result.provisional || provisional) && ' · regla provisoria'}
        </h2>
        <p className="text-[12.5px]">
          Brier medio {comma(result.mean_brier)} contra {comma(result.mean_brier_uniform)} de
          repartir parejo (más bajo es mejor) · habilidad {comma(result.brier_skill)} · log score{' '}
          {comma(result.mean_log_score)} contra {comma(result.mean_log_score_uniform)} (más cerca de
          0 es mejor).
        </p>
      </div>
      <table className="panel rounded-section text-[12px]">
        <thead>
          <tr className="text-left">
            <th className="px-2 py-1">Pregunta</th>
            <th className="px-2 py-1">Movimiento real</th>
            <th className="px-2 py-1">Tu prob. del tramo real</th>
            <th className="px-2 py-1">Brier</th>
          </tr>
        </thead>
        <tbody>
          {result.questions.map((q) => (
            <tr key={q.id}>
              <td className="px-2 py-1">
                {q.instrument_id} {q.timeframe} ×{q.horizon_bars}
              </td>
              <td className="px-2 py-1">
                {comma(q.move_pct)} % (hasta {when(q.outcome_end)})
              </td>
              <td className="px-2 py-1">
                {q.probabilities_pct
                  ? `${q.probabilities_pct[q.realized_bucket]} %`
                  : 'sin responder'}
              </td>
              <td className="px-2 py-1">
                {comma(q.brier)} / {comma(q.brier_uniform)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <button
        type="button"
        onClick={onBack}
        className="panel min-h-9 w-fit rounded-section px-3 text-[12.5px] hover:bg-surface"
      >
        Volver a los eventos
      </button>
    </section>
  )
}
