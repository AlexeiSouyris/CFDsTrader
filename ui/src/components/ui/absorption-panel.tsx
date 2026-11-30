/**
 * Absorción aproximada (#916, lección 11.4): lo que el motor marcó (`absorption.v1`), como tabla.
 * La UI no calcula nada. Provisoria y educativa: nunca es una señal de operar.
 */
import { focusLesson } from '@/lib/academy-locks'
import {
  CONFIRMATION_TEXT,
  SIDE_TEXT,
  levelText,
  type AbsorptionParams,
  type AbsorptionView,
} from '@/lib/absorption'
import { dateTimeUtc } from '@/lib/format'
import { cn } from '@/lib/utils'

/** La nota que acompaña siempre a la capa. */
export function AbsorptionNote({ volume, params }: { volume: boolean; params?: AbsorptionParams }) {
  return (
    <aside
      aria-label="Aviso de la absorción"
      data-absorption-note
      className="grid gap-1 text-[12px]"
    >
      <p>
        <strong>Educativo y provisorio: no es una señal de operar.</strong> Una aproximación desde
        velas (sin delta ni libro): mucho volumen, poco avance y un nivel del motor. Los umbrales
        son una propuesta que el dueño todavía no aprobó, y nadie los probó como ventaja.{' '}
        <a
          href="#academia"
          onClick={() => focusLesson('11.4')}
          className="font-semibold underline underline-offset-2"
        >
          Ver la lección 11.4
        </a>
        .
      </p>
      {params && (
        <p className="font-mono text-[11px] text-muted-foreground">
          Volumen ≥ {params.min_relative_volume} × la mediana de {params.median_bars} velas · rango
          ≤ {params.max_range_atr} ATR({params.atr_period}) · toque con {params.touch_tolerance_atr}{' '}
          ATR · giro en {params.confirm_bars} velas (contexto)
        </p>
      )}
      {!volume && (
        <p data-no-data className="text-muted-foreground">
          <strong>Sin datos:</strong> esta fuente no trae volumen (el CFD de IG no lo tiene). La
          absorción solo se mide con volumen real: elegí los futuros (CME o IBKR) como fuente.
        </p>
      )}
    </aside>
  )
}

const TONE = {
  confirmed: 'text-up',
  failed: 'text-down',
  expired: 'text-muted-foreground',
  pending: 'text-muted-foreground',
} as const

/** Las absorciones de la ventana, de la más nueva a la más vieja. */
export function AbsorptionPanel({ view }: { view: AbsorptionView }) {
  const events = [...view.events].reverse()
  return (
    <div className="grid gap-3" data-absorption>
      <AbsorptionNote volume={view.volume} params={view.params} />
      {view.volume &&
        (events.length === 0 ? (
          <p className="text-[12.5px]">Ninguna vela de la ventana cumple las tres condiciones.</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-[12px]">
              <caption className="sr-only">Absorciones marcadas por el motor</caption>
              <thead className="font-mono text-[10.5px] uppercase text-muted-foreground">
                <tr>
                  <th className="py-1 pr-3 font-normal">Vela (UTC)</th>
                  <th className="py-1 pr-3 font-normal">Lado</th>
                  <th className="py-1 pr-3 font-normal">Vol. rel.</th>
                  <th className="py-1 pr-3 font-normal">Rango</th>
                  <th className="py-1 pr-3 font-normal">Niveles</th>
                  <th className="py-1 font-normal">Después</th>
                </tr>
              </thead>
              <tbody>
                {events.map((e) => (
                  <tr key={`${e.start}-${e.side}`} className="border-t border-border align-top">
                    <td className="py-1 pr-3 font-mono">{dateTimeUtc(e.start)}</td>
                    <td className="py-1 pr-3">{SIDE_TEXT[e.side]}</td>
                    <td className="py-1 pr-3 font-mono">{e.relative_volume}×</td>
                    <td className="py-1 pr-3 font-mono">{e.range_atr} ATR</td>
                    <td className="py-1 pr-3">{e.levels.map(levelText).join('; ')}</td>
                    <td className={cn('py-1 font-mono', TONE[e.confirmation])}>
                      {CONFIRMATION_TEXT[e.confirmation]}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ))}
    </div>
  )
}
