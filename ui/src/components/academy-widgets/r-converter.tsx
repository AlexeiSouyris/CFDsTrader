/**
 * Lección 7.1 (#925): conversor puntos ↔ € ↔ R. Se elige el tamaño, la distancia al stop y el
 * resultado (en puntos o en €) y el motor devuelve las tres medidas (`academy_tool_r.v1`,
 * `cfds_risk::drill::r_measures`). La UI no hace la división.
 */
import { useId, useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { fetchRMeasures } from '@/lib/academy-tools'
import { decimal, parseDecimalInput, signed } from '@/lib/format'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

type Unit = 'points' | 'money'
const UNIT_LABEL: Record<Unit, string> = { points: 'En puntos', money: 'En €' }

/** Un número con signo escrito a mano, como texto decimal del contrato; `null` si no lo es. */
function signedInput(text: string): string | null {
  const t = text.trim().replace(/^[−–]/, '-')
  const neg = t.startsWith('-')
  const body = t.replace(/^[-+]/, '')
  if (/^0+([.,]0+)?$/.test(body)) return '0'
  const d = parseDecimalInput(body)
  return d === null ? null : neg ? `-${d}` : d
}

export function RConverter() {
  const id = useId()
  const [size, setSize] = useState('2')
  const [stop, setStop] = useState('40')
  const [unit, setUnit] = useState<Unit>('points')
  const [result, setResult] = useState('100')
  const s = parseDecimalInput(size)
  const st = parseDecimalInput(stop)
  const r = signedInput(result)
  const key = s && st && r ? `${s}|${st}|${unit}|${r}` : ''
  const state = useEngine(key, (signal) =>
    fetchRMeasures(
      unit === 'points' ? { size: s!, stop: st!, points: r! } : { size: s!, stop: st!, money: r! },
      signal,
    ),
  )
  return (
    <div className="grid gap-3" data-widget="r-converter">
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        <label className={label} htmlFor={`${id}-size`}>
          Tamaño (€ por punto)
          <input
            id={`${id}-size`}
            inputMode="decimal"
            className={field}
            value={size}
            onChange={(e) => setSize(e.target.value)}
          />
        </label>
        <label className={label} htmlFor={`${id}-stop`}>
          Distancia al stop (puntos)
          <input
            id={`${id}-stop`}
            inputMode="decimal"
            className={field}
            value={stop}
            onChange={(e) => setStop(e.target.value)}
          />
        </label>
        <div className="grid gap-1">
          <label className={label} htmlFor={`${id}-result`}>
            Resultado
          </label>
          <Segmented
            label="Unidad del resultado"
            options={['points', 'money']}
            value={unit}
            format={(u) => UNIT_LABEL[u as Unit]}
            onChange={(u) => setUnit(u as Unit)}
          />
          <input
            id={`${id}-result`}
            inputMode="decimal"
            aria-describedby={`${id}-hint`}
            className={cn(field, 'mt-0')}
            value={result}
            onChange={(e) => setResult(e.target.value)}
          />
        </div>
      </div>
      <p id={`${id}-hint`} className="text-[11.5px] text-muted-foreground">
        Con signo menos si fue en contra (por ejemplo −40).
      </p>
      {!key ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Escribí un tamaño y una distancia mayores que cero y un resultado.
        </p>
      ) : state.status === 'ok' ? (
        <dl
          aria-live="polite"
          className="grid grid-cols-2 gap-x-4 gap-y-1.5 text-[12.5px] sm:grid-cols-4"
        >
          <Measure k="1 R" v={`${decimal(state.data.one_r, 2)} €`} />
          <Measure k="Puntos" v={signed(state.data.points)} />
          <Measure k="Dinero" v={`${signed(state.data.money, 2)} €`} />
          <Measure
            k="Resultado en R"
            v={`${signed(state.data.r)} R`}
            cls={state.data.r.startsWith('-') ? 'text-down' : 'text-up'}
          />
        </dl>
      ) : (
        <EngineStatus state={state} idle="" />
      )}
      <Footnote>
        1 R = tamaño × distancia al stop, como en el examen de replay. En el backtest de
        investigación 1 R suma además el colchón por gaps (lección 7.3).
      </Footnote>
    </div>
  )
}

function Measure({ k, v, cls }: { k: string; v: string; cls?: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-[11px] text-muted-foreground">{k}</dt>
      <dd className={cn('font-mono text-[14px] font-semibold tabular-nums', cls)}>{v}</dd>
    </div>
  )
}
