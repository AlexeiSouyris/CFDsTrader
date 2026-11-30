/**
 * Lección 10.2 (#925): la plantilla de pre-registro y el libro del presupuesto global de alfa.
 *
 * - El libro, W de hoy, la apuesta máxima α_j, lo que paga y la W que dejaría vienen del motor
 *   (`academy_tool_alpha_budget.v1`: `config/research.toml` y el libro del registro).
 * - El filtro de borde bruto lo calcula el motor (`academy_tool_edge_filter.v1`).
 * - La plantilla es texto: se llena acá y se copia como Markdown. No se guarda en ningún lado ni
 *   congela nada (eso lo hace un PR con su `.sha256`).
 */
import { useId, useState } from 'react'

import {
  fetchAlphaBudget,
  fetchEdgeFilter,
  type AlphaBudget,
  type EdgeFilter,
} from '@/lib/academy-tools'
import { decimal, parseDecimalInput, percent } from '@/lib/format'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

const btn =
  'min-h-9 justify-self-start rounded-sm border border-border px-3 text-[12.5px] font-semibold transition-colors hover:bg-surface disabled:opacity-50'

const FIELDS = [
  ['hypothesis', 'Hipótesis', 'Qué se espera y por qué (con cita si la hay).'],
  ['rule', 'Regla completa', 'Entrada, salida, stop, tamaño, horario: medible, sin «se ve como».'],
  ['data', 'Datos y período', 'Instrumentos, timeframe, fechas, mitades y el fuera de muestra.'],
  [
    'criteria',
    'Criterios de voto',
    'Alfa con p < nivel, Sharpe deflactado ≥ 0,95 con el N al congelar, las dos mitades, costos × 1,5 y que agregue a comprar y mantener.',
  ],
  [
    'forbidden',
    'Prohibido después de ver resultados',
    'Cambiar la regla, los costos, el período o las mitades; otro timeframe «porque dio mejor»; mirar el fuera de muestra.',
  ],
  ['n', 'N al congelar', 'El N del Sharpe deflactado ese día.'],
] as const

type Key = (typeof FIELDS)[number][0]

/** Una fracción del motor como porcentaje con 4 decimales ("0.0475" → "4,7500 %"). Solo formato. */
const pct4 = (f: string) => `${percent(f, 4)} %`

export function PreRegistration() {
  const budget = useEngine('budget', (signal) => fetchAlphaBudget(signal), 0)
  return (
    <div className="grid gap-4" data-widget="pre-registration">
      {budget.status === 'ok' ? (
        <Ledger b={budget.data} />
      ) : (
        <EngineStatus state={budget} idle="" />
      )}
      <EdgeFilterForm />
      <Template b={budget.status === 'ok' ? budget.data : null} />
    </div>
  )
}

function Ledger({ b }: { b: AlphaBudget }) {
  return (
    <section className="grid gap-2" aria-label="Libro del presupuesto global">
      <h4 className="text-[12.5px] font-bold">Libro del presupuesto global</h4>
      <dl className="grid grid-cols-2 gap-x-4 gap-y-1.5 text-[12.5px] sm:grid-cols-4">
        <Item k="W hoy" v={pct4(b.wealth)} />
        <Item k="Apuesta máxima α_j" v={pct4(b.next_bet)} />
        <Item k="Paga al congelar" v={pct4(b.next_cost)} />
        <Item k="W después (sin premio)" v={pct4(b.wealth_after_next)} />
      </dl>
      <div className="overflow-auto rounded-sm border border-border">
        <table className="w-full text-[12px] tabular-nums">
          <caption className="sr-only">Filas del libro, como están en el registro</caption>
          <thead className="bg-surface text-[11px] text-muted-foreground">
            <tr>
              {[
                'Fecha',
                'Hipótesis',
                'Referencia',
                'α_j',
                'Costo',
                'Premio',
                'W antes',
                'W después',
              ].map((h) => (
                <th key={h} scope="col" className="px-2 py-1 text-left">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {b.ledger.map((r, i) => (
              <tr key={`${r.date}-${i}`} className="border-t border-border">
                <td className="px-2 py-1 font-mono">{r.date}</td>
                <td className="px-2 py-1">{r.hypothesis}</td>
                <td className="px-2 py-1">{r.reference}</td>
                <td className="px-2 py-1 font-mono">{r.bet}</td>
                <td className="px-2 py-1 font-mono">{r.cost}</td>
                <td className="px-2 py-1 font-mono">{r.payout}</td>
                <td className="px-2 py-1 font-mono">{r.wealth_before}</td>
                <td className="px-2 py-1 font-mono">{r.wealth_after}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Footnote>
        α = {pct4(b.alpha)}, desde el {b.start}; tope por hipótesis {pct4(b.max_bet)}, premio{' '}
        {pct4(b.payout)} solo si el fuera de muestra confirma. Lo descriptivo no gasta. Fuente:{' '}
        <code className="font-mono">config/research.toml</code> y{' '}
        <code className="font-mono">docs/analysis/registro-de-resultados.md</code>.
      </Footnote>
    </section>
  )
}

function EdgeFilterForm() {
  const id = useId()
  const [sigma, setSigma] = useState('40')
  const [cost, setCost] = useState('2.12')
  const [ic, setIc] = useState('')
  const s = parseDecimalInput(sigma)
  const c = parseDecimalInput(cost)
  const i = ic.trim() ? parseDecimalInput(ic) : undefined
  const key = s && c && i !== null ? `${s}|${c}|${i ?? ''}` : ''
  const state = useEngine(key, (signal) =>
    fetchEdgeFilter({ sigma: s!, cost: c!, ic: i ?? undefined }, signal),
  )
  return (
    <section className="grid gap-2" aria-label="Filtro de borde bruto">
      <h4 className="text-[12.5px] font-bold">Filtro de borde bruto (antes de gastar)</h4>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        <label className={label} htmlFor={`${id}-sigma`}>
          σ_h (puntos)
          <input
            id={`${id}-sigma`}
            inputMode="decimal"
            className={field}
            value={sigma}
            onChange={(e) => setSigma(e.target.value)}
          />
        </label>
        <label className={label} htmlFor={`${id}-cost`}>
          C por operación (puntos)
          <input
            id={`${id}-cost`}
            inputMode="decimal"
            className={field}
            value={cost}
            onChange={(e) => setCost(e.target.value)}
          />
        </label>
        <label className={label} htmlFor={`${id}-ic`}>
          IC con cita (vacío: el de config)
          <input
            id={`${id}-ic`}
            inputMode="decimal"
            className={field}
            value={ic}
            onChange={(e) => setIc(e.target.value)}
          />
        </label>
      </div>
      {!key ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Escribí σ_h y C mayores que cero (y el IC, si lo hay).
        </p>
      ) : state.status === 'ok' ? (
        <EdgeResult e={state.data} />
      ) : (
        <EngineStatus state={state} idle="" />
      )}
    </section>
  )
}

function EdgeResult({ e }: { e: EdgeFilter }) {
  return (
    <p aria-live="polite" className="text-[12.5px]">
      E_bruto = {decimal(e.ic)}
      {e.ic_is_default && ' (sin cita)'} × {decimal(e.sigma_h)} ={' '}
      <strong className="font-mono">{decimal(e.gross_edge)}</strong> puntos; k × C ={' '}
      {decimal(e.edge_cost_factor)} × {decimal(e.cost)} ={' '}
      <strong className="font-mono">{decimal(e.threshold)}</strong>.{' '}
      <strong className={e.passes ? 'text-up' : 'text-down'}>
        {e.passes
          ? 'Pasa el filtro: se puede congelar y paga su apuesta.'
          : 'No pasa: no se congela ni paga; queda «descartada por el filtro».'}
      </strong>
    </p>
  )
}

function Template({ b }: { b: AlphaBudget | null }) {
  const id = useId()
  const [text, setText] = useState<Record<Key, string>>(
    () => Object.fromEntries(FIELDS.map(([k]) => [k, ''])) as Record<Key, string>,
  )
  const [copied, setCopied] = useState<'ok' | 'error' | null>(null)
  const markdown = [
    '# Pre-registro',
    ...FIELDS.map(([k, title]) => `## ${title}\n\n${text[k].trim() || '(sin completar)'}`),
    '## Presupuesto global',
    b
      ? `W antes ${pct4(b.wealth)} · α_j ${pct4(b.next_bet)} · paga ${pct4(b.next_cost)} · W después ${pct4(b.wealth_after_next)}`
      : '(sin datos del motor)',
  ].join('\n\n')
  return (
    <section className="grid gap-2" aria-label="Plantilla de pre-registro">
      <h4 className="text-[12.5px] font-bold">Plantilla de pre-registro</h4>
      {FIELDS.map(([k, title, hint]) => (
        <label key={k} className={label} htmlFor={`${id}-${k}`}>
          {title}
          <textarea
            id={`${id}-${k}`}
            rows={k === 'n' ? 1 : 2}
            placeholder={hint}
            className={cn(field, 'resize-y normal-case tracking-normal')}
            value={text[k]}
            onChange={(e) => setText({ ...text, [k]: e.target.value })}
          />
        </label>
      ))}
      <button
        type="button"
        className={btn}
        onClick={() => {
          setCopied(null)
          if (!navigator.clipboard) {
            setCopied('error')
            return
          }
          navigator.clipboard.writeText(markdown).then(
            () => setCopied('ok'),
            () => setCopied('error'),
          )
        }}
      >
        Copiar como Markdown
      </button>
      {copied && (
        <p role="status" className={cn('text-[12px]', copied === 'error' && 'text-down')}>
          {copied === 'ok' ? 'Copiado.' : 'No se pudo copiar: el navegador no lo permitió.'}
        </p>
      )}
      <Footnote>
        La plantilla no se guarda ni congela nada: un pre-registro de verdad se congela en un PR,
        con su SHA-256 en un <code className="font-mono">.sha256</code> al lado, y agrega su fila al
        libro.
      </Footnote>
    </section>
  )
}

function Item({ k, v }: { k: string; v: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-[11px] text-muted-foreground">{k}</dt>
      <dd className="font-mono font-semibold tabular-nums">{v}</dd>
    </div>
  )
}
