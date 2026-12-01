/**
 * Pestaña "Energía" de la Terminal (#882): los inventarios y la producción semanales de la EIA
 * (ADR 0021), tal como los sirve el gateway (`gateway_energy.v1`). Sin cálculos: el cambio
 * semanal lo calcula el motor y se muestra rotulado como **cálculo nuestro**, no como dato de la
 * EIA (ADR 0021 §6.2). Cita la fuente con la fecha de publicación, sin logo. Es contexto, no una
 * señal. Sin gateway no hay ejemplo: se dice.
 */
import { EnergyRoutes } from '@/components/ui/energy-routes'
import { TankersPanel } from '@/components/ui/tankers-panel'
import type { EnergyPoint, EnergyUnit } from '@/lib/energy-contracts'
import { useEnergy } from '@/lib/energy-api'
import { dateTimeUtc, dateUtc, decimal, signed } from '@/lib/format'

const UNIT: Record<EnergyUnit, string> = {
  thousand_barrels: 'miles de barriles',
  thousand_barrels_per_day: 'miles de barriles por día',
  percent: '%',
  bcf: 'Bcf (miles de millones de pies cúbicos)',
}

const REPORT = { wpsr: 'petróleo (WPSR)', wngsr: 'gas natural (WNGSR)' } as const

const day = (periodEnd: string) => dateUtc(`${periodEnd}T00:00:00Z`)

function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

/** La cita que pide la EIA, con la fecha de publicación del dato más nuevo que se muestra. */
function citation(points: EnergyPoint[]): string {
  const last = points.reduce<string | null>(
    (best, p) =>
      p.released_at !== null && (best === null || Date.parse(p.released_at) > Date.parse(best))
        ? p.released_at
        : best,
    null,
  )
  return last === null
    ? 'Fuente: U.S. Energy Information Administration.'
    : `Fuente: U.S. Energy Information Administration (${dateUtc(last)}).`
}

function EiaWeekly() {
  const energy = useEnergy()
  if (energy.status !== 'ok') {
    return (
      <Note>
        {energy.status === 'loading'
          ? 'Pidiendo los datos de energía al gateway…'
          : 'Sin conexión con el gateway: no hay datos de energía para mostrar.'}
      </Note>
    )
  }
  const all = energy.data.series.flatMap((s) => s.points)
  if (all.length === 0) {
    return <Note>El gateway todavía no tiene datos de la EIA guardados.</Note>
  }
  return (
    <section aria-labelledby="terminal-energy-title" className="grid gap-2" data-terminal-energy>
      <h3
        id="terminal-energy-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Energía semanal de EE. UU. (EIA)
      </h3>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[36rem] text-[12.5px] tabular-nums">
          <thead>
            <tr className="text-left text-[11px] text-muted-foreground">
              <th scope="col" className="py-1 pr-2 font-semibold">
                Serie
              </th>
              <th scope="col" className="py-1 pr-2 font-semibold">
                Semana al
              </th>
              <th scope="col" className="py-1 pr-2 text-right font-semibold">
                Valor
              </th>
              <th scope="col" className="py-1 pr-2 text-right font-semibold">
                Cambio semanal<span className="block font-normal">cálculo nuestro</span>
              </th>
              <th scope="col" className="py-1 font-semibold">
                Publicado
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-border">
            {energy.data.series.map((s) => {
              const last = s.points.at(-1)
              return (
                <tr key={s.series_id} data-series={s.series_id}>
                  <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
                    <span className="block">{s.title}</span>
                    <span className="text-[11px] font-normal text-muted-foreground">
                      {REPORT[s.report]} · {UNIT[s.unit]}
                    </span>
                  </th>
                  {last === undefined ? (
                    <td colSpan={4} className="py-1.5 text-muted-foreground">
                      sin datos guardados
                    </td>
                  ) : (
                    <>
                      <td className="py-1.5 pr-2">{day(last.period_end)}</td>
                      <td className="py-1.5 pr-2 text-right font-semibold">
                        {decimal(last.value)}
                        {last.vintage === 'revised' && (
                          <span className="ml-1 text-[10.5px] font-normal text-muted-foreground">
                            (revisado)
                          </span>
                        )}
                      </td>
                      <td className="py-1.5 pr-2 text-right">
                        {last.change === null ? '—' : signed(last.change)}
                      </td>
                      <td className="py-1.5 text-[11px] text-muted-foreground">
                        {last.released_at === null ? (
                          'sin hora documentada'
                        ) : (
                          <time dateTime={last.released_at}>{dateTimeUtc(last.released_at)}</time>
                        )}
                      </td>
                    </>
                  )}
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
      <p className="text-[11px] text-muted-foreground">
        {citation(all)} Datos oficiales tal cual; el cambio semanal es un cálculo nuestro. Solo EE.
        UU. Es contexto, no una señal de compra o venta.
      </p>
    </section>
  )
}

/** La vista Energía (#992, antes pestaña de la Terminal): los datos semanales de la EIA, el globo de rutas de buques (#903) y los buques tanque con carga estimada (#1049). */
export function TerminalEnergy() {
  return (
    <div className="grid gap-6">
      <EiaWeekly />
      <EnergyRoutes />
      <TankersPanel />
    </div>
  )
}
