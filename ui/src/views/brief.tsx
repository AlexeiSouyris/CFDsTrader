/**
 * Brief diario (#1123, épica #1031): el resumen de las 06:00 UTC que escribió el modelo local con
 * los hechos de la base. Cada [n] lleva a su dato (tabla, hora desde la que se sabía y la vista
 * donde se ve). Lo arma y lo valida Python; la UI solo muestra. No es consejo de inversión.
 */
import { useEffect, useState } from 'react'

import {
  BriefError,
  PANEL_LABEL,
  briefParagraphs,
  briefParts,
  fetchBrief,
  type BriefFact,
  type DailyBrief,
} from '@/lib/brief-api'
import { dateTimeUtc } from '@/lib/format'
import { cn } from '@/lib/utils'

const errorText = (e: unknown) =>
  e instanceof BriefError && e.status === 404
    ? 'No hay brief de ese día.'
    : e instanceof BriefError && e.status === 503
      ? 'Todavía no hay ningún brief guardado.'
      : 'Sin brief: el gateway no respondió.'

const factId = (n: number) => `brief-fact-${n}`

/** Lleva el foco al hecho `n` de la lista (sin tocar el hash: el hash elige la vista). */
function goToFact(n: number) {
  const el = document.getElementById(factId(n))
  el?.scrollIntoView({ block: 'center' })
  el?.focus()
}

export function Cite({ n, fact }: { n: number; fact?: BriefFact }) {
  return (
    <button
      type="button"
      onClick={() => goToFact(n)}
      title={fact?.text ?? 'hecho inexistente'}
      aria-label={`Hecho ${n}`}
      className="mx-0.5 rounded px-0.5 align-super font-mono text-[10.5px] font-semibold text-primary underline-offset-2 hover:underline"
    >
      [{n}]
    </button>
  )
}

export function BriefText({ brief, className }: { brief: DailyBrief; className?: string }) {
  const byN = new Map(brief.facts.map((f) => [f.n, f]))
  return (
    <div className={cn('grid gap-2', className)}>
      {briefParagraphs(brief.text).map((p, i) => (
        <p key={i}>
          {briefParts(p).map((part, j) =>
            part.kind === 'text' ? (
              <span key={j}>{part.text}</span>
            ) : (
              <Cite key={j} n={part.n} fact={byN.get(part.n)} />
            ),
          )}
        </p>
      ))}
    </div>
  )
}

export function BriefView() {
  const [date, setDate] = useState('')
  const [state, setState] = useState<{ brief: DailyBrief | null; error: string | null }>({
    brief: null,
    error: null,
  })

  useEffect(() => {
    const ctrl = new AbortController()
    fetchBrief(date || undefined, ctrl.signal).then(
      (brief) => setState({ brief, error: null }),
      (e: unknown) => {
        if (!ctrl.signal.aborted) setState({ brief: null, error: errorText(e) })
      },
    )
    return () => ctrl.abort()
  }, [date])

  const { brief, error } = state
  return (
    <div className="grid min-w-0 gap-3">
      <div className="panel rounded-section flex flex-wrap items-end justify-between gap-3 px-2.5 py-2 text-[12.5px]">
        <p className="max-w-prose text-muted-foreground">
          Resumen descriptivo de lo que pasó y de la agenda del día, escrito por un modelo local con
          los datos citados. Cada número está en el dato que cita. No es una recomendación.
        </p>
        <label className="grid gap-0.5">
          <span className="font-semibold">Día</span>
          <input
            type="date"
            value={date}
            onChange={(e) => setDate(e.target.value)}
            className="min-h-9 rounded border border-border bg-transparent px-1"
          />
        </label>
      </div>
      {error && (
        <p role="alert" className="panel rounded-section px-2.5 py-2 text-[12.5px]">
          {error}
        </p>
      )}
      {!brief && !error && <p role="status">Pidiendo el brief al motor…</p>}
      {brief && (
        <>
          <article className="panel rounded-section grid gap-2 px-3 py-3 text-[14px] leading-relaxed">
            <header className="flex flex-wrap items-baseline justify-between gap-2 text-[12px] text-muted-foreground">
              <h2 className="text-[15px] font-bold text-foreground">
                Brief del {brief.brief_date}
              </h2>
              <span data-generator={brief.generator}>
                {brief.generator === 'llm'
                  ? `Escrito por ${brief.model?.name ?? 'el modelo local'}`
                  : 'Plantilla: los hechos tal cual (el modelo no pasó la validación o no estaba)'}{' '}
                · armado el {dateTimeUtc(brief.generated_at)}
              </span>
            </header>
            <BriefText brief={brief} />
            <p className="text-[11.5px] text-muted-foreground">{brief.disclaimer}</p>
          </article>
          <section className="panel rounded-section grid gap-1.5 px-2.5 py-2">
            <h3 className="text-[12.5px] font-semibold">Datos citados</h3>
            {brief.facts.length === 0 ? (
              <p className="text-[12.5px] text-muted-foreground">Sin datos para ese día.</p>
            ) : (
              <ol className="grid gap-1.5">
                {brief.facts.map((f) => (
                  <li
                    key={f.n}
                    id={factId(f.n)}
                    tabIndex={-1}
                    data-kind={f.kind}
                    className="grid gap-0.5 rounded px-1 py-0.5 text-[12.5px] outline-none focus:bg-muted"
                  >
                    <span>
                      <span className="font-mono font-semibold">[{f.n}]</span> {f.text}
                    </span>
                    <span className="text-[11px] text-muted-foreground">
                      {f.source} · se sabía desde el {dateTimeUtc(f.as_of)} ·{' '}
                      <a href={`#${f.panel}`} className="underline underline-offset-2">
                        Ver en {PANEL_LABEL[f.panel] ?? f.panel}
                      </a>
                    </span>
                  </li>
                ))}
              </ol>
            )}
          </section>
        </>
      )}
    </div>
  )
}
