/**
 * Lección 7.4 (#925): simulador de una mala racha. Desde un capital (que es también el máximo), una
 * pérdida de 1 R tras otra; en cada paso el motor dice la caída, el factor de la reducción gradual,
 * el riesgo en € y en qué pérdida salta el kill switch (`academy_tool_streak.v1`,
 * `cfds_risk::drill::losing_streak` con `config/risk.toml`). La UI solo va mostrando los pasos.
 */
import { useId, useState } from 'react'

import { fetchStreak, type Streak } from '@/lib/academy-tools'
import { decimal, parseDecimalInput } from '@/lib/format'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

const btn =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold transition-colors hover:bg-surface disabled:opacity-50'

export function LosingStreak() {
  const id = useId()
  const [equity, setEquity] = useState('10000')
  const e = parseDecimalInput(equity)
  const state = useEngine(e ?? '', (signal) => fetchStreak(e!, signal))
  return (
    <div className="grid gap-3" data-widget="losing-streak">
      <label className={cn(label, 'max-w-60')} htmlFor={`${id}-equity`}>
        Capital inicial (es también el máximo), €
        <input
          id={`${id}-equity`}
          inputMode="decimal"
          className={field}
          value={equity}
          onChange={(ev) => setEquity(ev.target.value)}
        />
      </label>
      {state.status === 'ok' ? (
        <Steps key={state.data.equity} s={state.data} />
      ) : (
        <EngineStatus state={state} idle="Escribí un capital mayor que cero." />
      )}
    </div>
  )
}

function Steps({ s }: { s: Streak }) {
  const [shown, setShown] = useState(1)
  const total = s.steps.length
  const visible = s.steps.slice(0, shown)
  const last = visible[visible.length - 1]
  const done = shown >= total
  return (
    <div className="grid gap-2.5">
      <p className="text-[12.5px]">
        Riesgo por operación {decimal(s.risk_per_trade_pct)} % · kill switch al{' '}
        {decimal(s.max_drawdown_pct)} % de caída, con{' '}
        <strong className="font-mono tabular-nums">{decimal(s.kill_switch_equity, 2)} €</strong>
      </p>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={btn} disabled={done} onClick={() => setShown(shown + 1)}>
          Otra pérdida
        </button>
        <button type="button" className={btn} disabled={done} onClick={() => setShown(total)}>
          Hasta el kill switch
        </button>
        <button type="button" className={btn} disabled={shown === 1} onClick={() => setShown(1)}>
          Empezar de nuevo
        </button>
      </div>
      {last && (
        <p aria-live="polite" className="text-[12.5px]">
          {`Pérdida ${last.n}: caída ${decimal(last.drawdown_pct, 2)} %, factor ${decimal(last.factor)}, se arriesgaron ${decimal(last.risk_money, 2)} € y queda ${decimal(last.equity_after, 2)} €.`}
          {last.kill_switch && (
            <strong className="text-down">
              {` Salta el kill switch: caída de ${decimal(last.drawdown_after_pct, 2)} %. No se abre nada más hasta que el dueño lo decida.`}
            </strong>
          )}
        </p>
      )}
      <div className="max-h-72 overflow-auto rounded-sm border border-border">
        <table className="w-full text-[12px] tabular-nums">
          <caption className="sr-only">Pérdidas seguidas de 1 R, como las calcula el motor</caption>
          <thead className="sticky top-0 bg-surface text-[11px] text-muted-foreground">
            <tr>
              <th scope="col" className="px-2 py-1 text-left">
                #
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Capital antes
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Caída
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Factor
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Riesgo
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Pierde
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Capital después
              </th>
            </tr>
          </thead>
          <tbody>
            {visible.map((x) => (
              <tr
                key={x.n}
                data-kill={x.kill_switch || undefined}
                className={cn(
                  'border-t border-border',
                  x.kill_switch && 'bg-down/10 font-semibold',
                )}
              >
                <td className="px-2 py-1">{x.n}</td>
                <td className="px-2 py-1 text-right font-mono">{decimal(x.equity_before, 2)}</td>
                <td className="px-2 py-1 text-right font-mono">{decimal(x.drawdown_pct, 2)} %</td>
                <td className="px-2 py-1 text-right font-mono">{decimal(x.factor)}</td>
                <td className="px-2 py-1 text-right font-mono">{decimal(x.risk_pct)} %</td>
                <td className="px-2 py-1 text-right font-mono text-down">
                  −{decimal(x.risk_money, 2)}
                </td>
                <td className="px-2 py-1 text-right font-mono">
                  {decimal(x.equity_after, 2)}
                  {x.kill_switch && ' · kill switch'}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Footnote>
        Cada pérdida es de 1 R entero y puede ser de un día distinto: la racha no aplica el corte
        por pérdida diaria ({decimal(s.max_daily_loss_pct)} %). Es simulación con los límites de{' '}
        <code className="font-mono">config/risk.toml</code>; no mira ninguna estrategia.
      </Footnote>
    </div>
  )
}
