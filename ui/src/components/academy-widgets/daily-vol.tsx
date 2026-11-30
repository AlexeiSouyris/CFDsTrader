/**
 * Lección 6.3 (#925): la volatilidad realizada y el ATR diario de los últimos días, con el tercio de
 * cada día, tal como los guardó el motor (`academy_tool_daily_vol.v1`: `daily_indicator.v1` y
 * `daily_vol_tercile.v1`). No hay RSI ni VWAP porque el motor no los calcula. La UI no recalcula:
 * junta las dos listas por día y les da formato.
 */
import { useId, useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { fetchDailyVol, type DailyVol } from '@/lib/academy-tools'
import { decimal, percent } from '@/lib/format'
import { instrumentLabel, useInstrumentNames, useInstruments } from '@/lib/liquidity-api'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

const DAYS = ['10', '20', '60'] as const
const TERCILE: Record<'low' | 'mid' | 'high', [string, string]> = {
  low: ['bajo', 'text-muted-foreground'],
  mid: ['medio', ''],
  high: ['alto', 'text-down'],
}

export function DailyVolTable() {
  const id = useId()
  const catalog = useInstruments()
  const names = useInstrumentNames()
  const ids =
    catalog.status === 'ok' && Array.isArray(catalog.data?.instruments)
      ? catalog.data.instruments.map((i) => i.id)
      : []
  const [picked, setPicked] = useState<string | null>(null)
  const instrument =
    picked ?? (catalog.status === 'ok' ? catalog.data.default_instrument : null) ?? ids[0] ?? ''
  const [days, setDays] = useState<(typeof DAYS)[number]>('20')
  const state = useEngine(instrument ? `${instrument}|${days}` : '', (signal) =>
    fetchDailyVol(instrument, Number(days), signal),
  )
  return (
    <div className="grid gap-3" data-widget="daily-vol">
      <div className="flex flex-wrap items-end gap-3">
        <label className={cn(label, 'w-56')} htmlFor={`${id}-instrument`}>
          Instrumento
          <select
            id={`${id}-instrument`}
            className={field}
            value={instrument}
            onChange={(e) => setPicked(e.target.value)}
          >
            {ids.map((i) => (
              <option key={i} value={i}>
                {instrumentLabel(names, i)}
              </option>
            ))}
          </select>
        </label>
        <Segmented
          label="Días"
          options={DAYS}
          value={days}
          format={(d) => `${d} días`}
          onChange={(d) => setDays(d as (typeof DAYS)[number])}
        />
      </div>
      {state.status === 'ok' ? (
        <Table v={state.data} />
      ) : (
        <EngineStatus
          state={state}
          idle={
            catalog.status === 'error'
              ? 'Sin el catálogo del motor no hay instrumentos para elegir.'
              : 'Pidiendo los instrumentos al motor…'
          }
        />
      )}
    </div>
  )
}

function Table({ v }: { v: DailyVol }) {
  const terciles = new Map(v.terciles.map((t) => [t.day, t.tercile]))
  const rows = [...v.indicators].reverse()
  if (rows.length === 0)
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        El motor no tiene indicadores diarios guardados de {v.instrument_id} en estos días.
      </p>
    )
  return (
    <div className="grid gap-2">
      <div className="max-h-72 overflow-auto rounded-sm border border-border">
        <table className="w-full text-[12px] tabular-nums">
          <caption className="sr-only">
            Volatilidad realizada, ATR diario y tercio de {v.instrument_id}, del más nuevo al más
            viejo
          </caption>
          <thead className="sticky top-0 bg-surface text-[11px] text-muted-foreground">
            <tr>
              <th scope="col" className="px-2 py-1 text-left">
                Día
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                Volatilidad ({v.realized_vol_window} días)
              </th>
              <th scope="col" className="px-2 py-1 text-right">
                ATR({v.atr_period}) diario
              </th>
              <th scope="col" className="px-2 py-1 text-left">
                Tercio ({v.vol_tercile_years} años)
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const t = terciles.get(r.day) ?? null
              return (
                <tr key={r.day} className="border-t border-border">
                  <td className="px-2 py-1 font-mono">{r.day}</td>
                  <td className="px-2 py-1 text-right font-mono">
                    {r.realized_vol === null ? '—' : `${percent(r.realized_vol, 2)} %`}
                  </td>
                  <td className="px-2 py-1 text-right font-mono">
                    {r.atr === null ? '—' : decimal(r.atr, 2)}
                  </td>
                  <td className={cn('px-2 py-1', t && TERCILE[t][1])}>
                    {t ? TERCILE[t][0] : 'sin tercio'}
                  </td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
      <Footnote>
        Valores guardados por el motor al cierre de cada vela diaria (nunca cambian después). «—»:
        calentamiento, sin datos suficientes. El tercio compara la volatilidad del día con la de los{' '}
        {v.vol_tercile_years} años anteriores: es contexto para los análogos y el ML, no una señal.
      </Footnote>
    </div>
  )
}
