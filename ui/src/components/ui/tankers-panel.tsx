/**
 * Buques tanque en la vista Energía (#1049): la foto más nueva que sirve el gateway
 * (`gateway_tankers.v1`). La carga es una **estimación** por el calado que declara la
 * tripulación (adaptado de Tanker Tracker, MIT), no una medición. El posible almacenamiento
 * flotante y la coincidencia con la lista SDN de OFAC (ADR 0024, apagada hasta su aprobación) se
 * muestran como contexto con incertidumbre. Sin cálculos: el resumen lo cuenta el gateway.
 */
import { dateTimeUtc } from '@/lib/format'
import { useTankers } from '@/lib/tankers-api'
import type { LoadState, TankerData } from '@/lib/tankers-contracts'

const STATE: Record<LoadState, string> = {
  laden: 'cargado',
  partly_laden: 'parcialmente cargado',
  ballast: 'en lastre',
  unknown: 'sin estimación',
}

const int = (n: number) => n.toLocaleString('es-ES', { maximumFractionDigits: 0 })

function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

function Cargo({ v }: { v: TankerData }) {
  if (v.cargo_t === null) return <>{v.reason ?? '—'}</>
  return (
    <>
      ≈ {int(v.cargo_t)} t
      {v.barrels_low !== null && v.barrels_high !== null && (
        <span className="block text-[11px] text-muted-foreground">
          {int(v.barrels_low)}–{int(v.barrels_high)} barriles
        </span>
      )}
    </>
  )
}

function List({ title, rows, kind }: { title: string; rows: TankerData[]; kind: string }) {
  if (rows.length === 0) return null
  return (
    <div className="overflow-x-auto" data-tankers-list={kind}>
      <table className="w-full min-w-[34rem] text-[12.5px] tabular-nums">
        <caption className="pb-1 text-left text-[11px] font-semibold text-muted-foreground">
          {title}
        </caption>
        <thead>
          <tr className="text-left text-[11px] text-muted-foreground">
            <th scope="col" className="py-1 pr-2 font-semibold">
              Buque
            </th>
            <th scope="col" className="py-1 pr-2 font-semibold">
              Estado
            </th>
            <th scope="col" className="py-1 pr-2 font-semibold">
              Carga estimada
            </th>
            <th scope="col" className="py-1 font-semibold">
              {kind === 'sanctioned' ? 'Lista' : 'Quieto desde'}
            </th>
          </tr>
        </thead>
        <tbody className="divide-y divide-border">
          {rows.map((v) => (
            <tr key={v.mmsi} data-mmsi={v.mmsi}>
              <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
                {v.name ?? `MMSI ${v.mmsi}`}
                <span className="block text-[11px] font-normal text-muted-foreground">
                  {v.size_class ?? 'clase desconocida'} · {v.zone_id}
                </span>
              </th>
              <td className="py-1.5 pr-2">{STATE[v.load_state]}</td>
              <td className="py-1.5 pr-2">
                <Cargo v={v} />
              </td>
              <td className="py-1.5 text-[11px] text-muted-foreground">
                {kind === 'sanctioned' ? (
                  <>
                    {v.sanction_programs ?? 'OFAC SDN'}
                    {v.sanction_list_at !== null && (
                      <span className="block">
                        lista del{' '}
                        <time dateTime={v.sanction_list_at}>{dateTimeUtc(v.sanction_list_at)}</time>
                      </span>
                    )}
                  </>
                ) : v.stationary_since === null ? (
                  '—'
                ) : (
                  <time dateTime={v.stationary_since}>{dateTimeUtc(v.stationary_since)}</time>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

export function TankersPanel() {
  const tankers = useTankers()
  let body
  if (tankers.status !== 'ok') {
    body = (
      <Note>
        {tankers.status === 'loading'
          ? 'Pidiendo los buques tanque al gateway…'
          : 'Sin conexión con el gateway: no hay buques tanque para mostrar.'}
      </Note>
    )
  } else if (tankers.data.computed_at === null) {
    body = <Note>El gateway todavía no tiene una foto reciente de buques tanque.</Note>
  } else {
    const { summary: s, vessels, computed_at } = tankers.data
    body = (
      <>
        <dl
          className="grid grid-cols-2 gap-x-4 gap-y-1 text-[12.5px] sm:grid-cols-4"
          data-tankers-summary
        >
          {(
            [
              ['Buques vistos', s.vessels],
              ['Cargados', s.laden],
              ['Parcialmente cargados', s.partly_laden],
              ['En lastre', s.ballast],
              ['Sin estimación', s.unknown],
              ['Posible almacenamiento flotante', s.floating_storage],
              ['En la lista SDN de OFAC', s.sanctioned],
            ] as const
          ).map(([label, n]) => (
            <div key={label}>
              <dt className="text-[11px] text-muted-foreground">{label}</dt>
              <dd className="font-semibold tabular-nums">{int(n)}</dd>
            </div>
          ))}
          <div>
            <dt className="text-[11px] text-muted-foreground">Carga estimada a bordo</dt>
            <dd className="font-semibold tabular-nums">≈ {int(s.cargo_t)} t</dd>
          </div>
        </dl>
        <List
          title="Posible almacenamiento flotante (cargado y quieto 7 días o más)"
          rows={vessels.filter((v) => v.floating_storage)}
          kind="floating"
        />
        <List
          title="Coincidencia con la lista SDN de OFAC (por IMO o MMSI)"
          rows={vessels.filter((v) => v.sanction_name !== null)}
          kind="sanctioned"
        />
        <p className="text-[11px] text-muted-foreground">
          Foto del <time dateTime={computed_at}>{dateTimeUtc(computed_at)}</time>.{' '}
          {tankers.data.source}. La carga sale del calado que escribe la tripulación: es una
          estimación, no una medición. Solo se ven los buques con AIS encendido en las zonas que
          escuchamos. Una coincidencia con la lista de sanciones es de identificador, no prueba de
          nada. Es contexto, no una señal de compra o venta.
        </p>
      </>
    )
  }
  return (
    <section aria-labelledby="tankers-title" className="grid gap-2" data-tankers>
      <h3
        id="tankers-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Buques tanque: carga estimada
      </h3>
      {body}
    </section>
  )
}
