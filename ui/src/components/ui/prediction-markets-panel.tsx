/**
 * Probabilidades de mercado (#1131, ADR 0028): lo que implican los precios de Kalshi y Polymarket
 * para la próxima decisión de la Fed, al lado de nuestra curva del Tesoro, y para eventos
 * geopolíticos (`gateway_prediction_markets.v1`). Todo lo arma el motor; acá solo se muestra.
 * **Informativo, no es asesoramiento ni una señal**: el aviso va siempre arriba.
 */
import { dateTimeUtc, dateUtc, decimal, percent } from '@/lib/format'
import type {
  FedBucket,
  FedMeeting,
  PredictionEvent,
  PriceMethod,
  TreasuryYield,
} from '@/lib/prediction-markets'
import { usePredictionMarkets } from '@/lib/prediction-markets'

const VENUE = { kalshi: 'Kalshi', polymarket: 'Polymarket' } as const
const METHOD: Record<PriceMethod, string> = {
  mid: 'punto medio',
  last: 'último precio',
  none: 'sin precio',
}

function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

const pct = (p: string | null) => (p === null ? '—' : `${percent(p)} %`)

/** «hasta 4,25 %», «4,25 % a 4,5 %», «más de 4,5 %»: el límite superior de la tasa objetivo. */
function range(b: FedBucket): string {
  if (b.low === null && b.high !== null) return `hasta ${decimal(b.high)} %`
  if (b.high === null && b.low !== null) return `más de ${decimal(b.low)} %`
  return `más de ${decimal(b.low ?? '')} % y hasta ${decimal(b.high ?? '')} %`
}

function Fed({ fed, treasury }: { fed: FedMeeting | null; treasury: TreasuryYield[] }) {
  return (
    <section aria-labelledby="pm-fed-title" className="grid gap-2" data-pm-fed>
      <h4 id="pm-fed-title" className="text-[12.5px] font-semibold">
        Próxima decisión de la Fed vs nuestra curva del Tesoro
      </h4>
      <div className="grid gap-4 md:grid-cols-2">
        <div className="grid content-start gap-1">
          {fed === null ? (
            <Note>Sin foto reciente de Kalshi para la próxima reunión.</Note>
          ) : (
            <>
              <p className="text-[12px] text-muted-foreground">
                {fed.event_title} · cierra{' '}
                <time dateTime={fed.close_time}>{dateTimeUtc(fed.close_time)}</time> · Kalshi, leído{' '}
                <time dateTime={fed.retrieved_at}>{dateTimeUtc(fed.retrieved_at)}</time>
              </p>
              {fed.monotone ? (
                <table className="w-full text-[12.5px] tabular-nums">
                  <caption className="sr-only">
                    Probabilidad implícita del límite superior de la tasa objetivo
                  </caption>
                  <thead>
                    <tr className="text-left text-[11px] text-muted-foreground">
                      <th scope="col" className="py-1 pr-2 font-semibold">
                        Límite superior después de la reunión
                      </th>
                      <th scope="col" className="py-1 text-right font-semibold">
                        Probabilidad implícita
                      </th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border">
                    {fed.buckets.map((b) => (
                      <tr key={`${b.low}-${b.high}`}>
                        <th scope="row" className="py-1 pr-2 text-left font-normal">
                          {range(b)}
                        </th>
                        <td className="py-1 text-right font-semibold">{pct(b.probability)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : (
                <ul className="grid gap-0.5 text-[12.5px] tabular-nums">
                  {fed.strikes.map((s) => (
                    <li key={s.market_id}>
                      Más de {decimal(s.floor_strike)} %: {pct(s.probability_above)}{' '}
                      <span className="text-[11px] text-muted-foreground">
                        ({METHOD[s.method]})
                      </span>
                    </li>
                  ))}
                  <li className="text-[11px] text-muted-foreground">
                    Los precios no son coherentes entre strikes: no se arman rangos.
                  </li>
                </ul>
              )}
            </>
          )}
        </div>
        <div className="grid content-start gap-1">
          {treasury.length === 0 ? (
            <Note>Sin rendimientos del Tesoro guardados.</Note>
          ) : (
            <table className="w-full text-[12.5px] tabular-nums">
              <caption className="sr-only">Rendimientos del Tesoro de EE. UU.</caption>
              <thead>
                <tr className="text-left text-[11px] text-muted-foreground">
                  <th scope="col" className="py-1 pr-2 font-semibold">
                    Plazo
                  </th>
                  <th scope="col" className="py-1 pr-2 text-right font-semibold">
                    Rendimiento
                  </th>
                  <th scope="col" className="py-1 font-semibold">
                    Día
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                {treasury.map((t) => (
                  <tr key={t.tenor}>
                    <th scope="row" className="py-1 pr-2 text-left font-normal">
                      {t.tenor.replace('_', ',')}
                    </th>
                    <td className="py-1 pr-2 text-right font-semibold">{decimal(t.yield_pct)} %</td>
                    <td className="py-1 text-[11px] text-muted-foreground">
                      {dateUtc(`${t.ref_date}T00:00:00Z`)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </section>
  )
}

function Events({ events }: { events: PredictionEvent[] }) {
  return (
    <section aria-labelledby="pm-events-title" className="grid gap-2" data-pm-events>
      <h4 id="pm-events-title" className="text-[12.5px] font-semibold">
        Eventos (Fed y geopolítica)
      </h4>
      {events.length === 0 ? (
        <Note>Sin fotos recientes de eventos.</Note>
      ) : (
        <ul className="grid gap-3">
          {events.map((e) => (
            <li key={`${e.venue}-${e.event_id}`} className="grid gap-1">
              <p className="text-[12.5px] font-semibold">
                {e.event_title || e.event_id}{' '}
                <span className="text-[11px] font-normal text-muted-foreground">
                  {VENUE[e.venue]} · leído{' '}
                  <time dateTime={e.retrieved_at}>{dateTimeUtc(e.retrieved_at)}</time>
                </span>
              </p>
              <ul className="grid gap-0.5 text-[12px] tabular-nums">
                {e.markets.map((m) => (
                  <li key={m.market_id} className="flex justify-between gap-3">
                    <span className="min-w-0">{m.label ?? m.question}</span>
                    <span className="shrink-0 font-semibold">
                      {pct(m.probability)}{' '}
                      <span className="text-[11px] font-normal text-muted-foreground">
                        ({METHOD[m.method]})
                      </span>
                    </span>
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

export function PredictionMarketsPanel() {
  const pm = usePredictionMarkets()
  return (
    <section aria-labelledby="pm-title" className="grid gap-3" data-prediction-markets>
      <h3
        id="pm-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Probabilidades de mercado
      </h3>
      <aside aria-label="Aviso de los mercados de predicción" className="text-[12px]">
        <strong>Informativo, no es asesoramiento ni una señal.</strong>{' '}
        {pm.status === 'ok'
          ? pm.data.disclaimer
          : 'Precios de mercados de predicción: no son probabilidades «reales».'}
      </aside>
      {pm.status !== 'ok' ? (
        <Note>
          {pm.status === 'loading'
            ? 'Pidiendo las probabilidades de mercado al gateway…'
            : 'Sin conexión con el gateway: no hay probabilidades de mercado para mostrar.'}
        </Note>
      ) : (
        <>
          {pm.data.fed === null && pm.data.events.length === 0 && (
            <Note>
              Sin datos todavía: no hay fotos guardadas de Kalshi ni de Polymarket. Aparecen después
              de la próxima lectura horaria.
            </Note>
          )}
          <Fed fed={pm.data.fed} treasury={pm.data.treasury} />
          <Events events={pm.data.events} />
        </>
      )}
    </section>
  )
}
