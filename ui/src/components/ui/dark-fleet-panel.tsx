/**
 * Flota oscura (#1120): la lista de huecos de AIS de buques tanque en zonas de transbordo que
 * calcula el motor (`/api/v1/ais/dark-fleet`), con su definición y el aviso «hueco de AIS ≠
 * apagado intencional». El almacenamiento flotante viene de la foto de buques tanque (#1058). La
 * UI solo muestra: no calcula nada.
 */
import type { GatewayDarkFleet } from '@/lib/ais-contracts'
import { dateTimeUtc, decimal } from '@/lib/format'

const num = (n: number, digits = 1) => decimal(n.toFixed(digits))

export function DarkFleetPanel({
  data,
  state,
}: {
  data: GatewayDarkFleet | null
  state: 'loading' | 'error' | 'ok'
}) {
  const boxName = new Map(data?.boxes.map((b) => [b.id, b.name]) ?? [])
  return (
    <section aria-labelledby="dark-fleet-title" className="grid gap-2" data-dark-fleet>
      <h3
        id="dark-fleet-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Huecos de AIS en zonas de transbordo (STS)
      </h3>
      {!data ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          {state === 'loading'
            ? 'Pidiendo los huecos de AIS al gateway…'
            : 'Sin conexión con el gateway: los huecos de AIS no están.'}
        </p>
      ) : data.gaps.length === 0 ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Ningún buque tanque quedó callado {data.definition.min_gap_hours} h o más en las zonas de
          transbordo en los últimos {data.definition.lookback_days} días.
        </p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full min-w-[30rem] text-[12px] tabular-nums">
            <caption className="sr-only">Huecos de AIS de buques tanque</caption>
            <thead>
              <tr className="text-left text-[11px] text-muted-foreground">
                <th scope="col" className="py-1 pr-2 font-semibold">
                  Buque
                </th>
                <th scope="col" className="py-1 pr-2 font-semibold">
                  Zona
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  Callado
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  Reapareció
                </th>
                <th scope="col" className="py-1 text-right font-semibold">
                  Se movió
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {data.gaps.map((g) => (
                <tr key={`${g.mmsi}-${g.last_seen.at}`} data-gap-mmsi={g.mmsi}>
                  <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
                    {g.name ?? `MMSI ${g.mmsi}`}
                    {g.floating_storage && (
                      <span className="block text-[11px] font-normal text-muted-foreground">
                        posible almacenamiento flotante
                      </span>
                    )}
                  </th>
                  <td className="py-1.5 pr-2">{boxName.get(g.box_id) ?? g.box_id}</td>
                  <td className="py-1.5 pr-2 text-right">
                    {num(g.hours)} h
                    <span className="block text-[11px] text-muted-foreground">
                      desde {dateTimeUtc(g.last_seen.at)}
                    </span>
                  </td>
                  <td className="py-1.5 pr-2 text-right">
                    {dateTimeUtc(g.reappeared.at)}
                    <span className="block text-[11px] text-muted-foreground">
                      {g.reappeared_inside ? 'dentro de la zona' : 'fuera de la zona'}
                    </span>
                  </td>
                  <td className="py-1.5 text-right">
                    {num(g.moved_km)} km
                    <span className="block text-[11px] text-muted-foreground">
                      fuente {num(g.coverage * 100, 0)} % de las horas
                    </span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {data && (
        <p className="text-[11px] text-muted-foreground">
          <strong className="font-semibold text-foreground">{data.uncertainty}</strong> Hueco =
          última posición dentro de la zona y la siguiente {data.definition.min_gap_hours} h o más
          después, con la fuente viendo la zona en al menos{' '}
          {num(data.definition.min_coverage * 100, 0)} % de esas horas. Al {dateTimeUtc(data.as_of)}
          . Fuente: {data.source}.
        </p>
      )}
    </section>
  )
}
