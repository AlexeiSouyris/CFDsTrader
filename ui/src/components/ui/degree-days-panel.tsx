/**
 * Grados-día vs normal + inventario de destilados de la EIA (#1131, ADR 0027 y 0021). Por semana
 * de sábado a viernes: grados-día de calefacción (HDD) y de refrigeración (CDD) de NOAA CPC,
 * ponderados por población, contra la normal (`gateway_degree_days.v1`), y al lado el inventario de
 * destilados de esa misma semana (`gateway_energy.v1`, serie `PET.WDISTUS1.W`). Las sumas, las
 * diferencias y el cambio semanal los calcula el motor; acá solo se ponen en la misma fila por la
 * fecha del viernes. Contexto, no una señal.
 */
import type { DegreeDaysWeek } from '@/lib/degree-days'
import { useDegreeDays } from '@/lib/degree-days'
import { useEnergy } from '@/lib/energy-api'
import type { EnergyPoint } from '@/lib/energy-contracts'
import { dateTimeUtc, dateUtc, decimal, signed } from '@/lib/format'

/** Serie de la EIA de los destilados (`config/eia.toml`). */
export const DISTILLATE = 'PET.WDISTUS1.W'

const day = (d: string) => dateUtc(`${d}T00:00:00Z`)

function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

function Row({ w, stock }: { w: DegreeDaysWeek; stock: EnergyPoint | undefined }) {
  return (
    <tr data-week={w.week_end}>
      <th scope="row" className="py-1.5 pr-2 text-left font-semibold whitespace-nowrap">
        {day(w.week_end)}
        {!w.complete && (
          <span className="block text-[10.5px] font-normal text-muted-foreground">
            incompleta ({Math.min(w.days_hdd, 7)}/7 días)
          </span>
        )}
      </th>
      <td className="py-1.5 pr-2 text-right">{decimal(w.hdd)}</td>
      <td className="py-1.5 pr-2 text-right text-muted-foreground">{decimal(w.hdd_normal)}</td>
      <td className="py-1.5 pr-2 text-right font-semibold">{signed(w.hdd_vs_normal)}</td>
      <td className="py-1.5 pr-2 text-right">{decimal(w.cdd)}</td>
      <td className="py-1.5 pr-2 text-right">{signed(w.cdd_vs_normal)}</td>
      <td className="py-1.5 pr-2 text-right">{stock ? decimal(stock.value) : '—'}</td>
      <td className="py-1.5 text-right">{stock?.change == null ? '—' : signed(stock.change)}</td>
    </tr>
  )
}

export function DegreeDaysPanel() {
  const dd = useDegreeDays()
  const energy = useEnergy()
  if (dd.status !== 'ok') {
    return (
      <Note>
        {dd.status === 'loading'
          ? 'Pidiendo los grados-día al gateway…'
          : 'Sin conexión con el gateway: no hay grados-día para mostrar.'}
      </Note>
    )
  }
  const stocks = new Map<string, EnergyPoint>(
    energy.status === 'ok'
      ? (energy.data.series.find((s) => s.series_id === DISTILLATE)?.points ?? []).map((p) => [
          p.period_end,
          p,
        ])
      : [],
  )
  const d = dd.data
  const empty = d.last_available_at === null
  return (
    <section aria-labelledby="degree-days-title" className="grid gap-2" data-degree-days>
      <h3
        id="degree-days-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Grados-día vs normal + inventario de destilados (EIA)
      </h3>
      {empty ? (
        <Note>
          Todavía no hay grados-día guardados: la fuente (NOAA CPC) está apagada hasta que se
          apruebe el ADR 0027.
        </Note>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full min-w-[40rem] text-[12.5px] tabular-nums">
            <caption className="sr-only">
              Grados-día semanales de {d.region} contra la normal y el inventario de destilados
            </caption>
            <thead>
              <tr className="text-left text-[11px] text-muted-foreground">
                <th scope="col" className="py-1 pr-2 font-semibold">
                  Semana al
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  HDD
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  Normal
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  HDD vs normal<span className="block font-normal">cálculo nuestro</span>
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  CDD
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  CDD vs normal
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  Destilados<span className="block font-normal">miles de barriles</span>
                </th>
                <th scope="col" className="py-1 text-right font-semibold">
                  Cambio<span className="block font-normal">cálculo nuestro</span>
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {[...d.weeks].reverse().map((w) => (
                <Row key={w.week_end} w={w} stock={stocks.get(w.week_end)} />
              ))}
            </tbody>
          </table>
        </div>
      )}
      <p className="text-[11px] text-muted-foreground">
        Fuente: {d.source}
        {d.normals_period ? `, normal ${d.normals_period}` : ''}
        {d.last_available_at && (
          <>
            {' '}
            · leído <time dateTime={d.last_available_at}>{dateTimeUtc(d.last_available_at)}</time>
          </>
        )}
        . Inventario: U.S. Energy Information Administration. {d.note}
      </p>
    </section>
  )
}
