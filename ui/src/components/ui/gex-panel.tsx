/**
 * Panel GEX del SPX (#1086, lección 11.3): la foto más nueva que sirve el gateway
 * (`gateway_gex.v1`). Barras de GEX neto por strike, el régimen (signo del total) y los niveles,
 * en SPX y llevados a US500/ES con la base estimada. **Estimación** con un supuesto de posición de
 * los dealers que puede estar al revés; no es una señal. La UI no calcula niveles: solo escala
 * las barras para dibujarlas.
 */
import { focusLesson } from '@/lib/academy-locks'
import { dateTimeUtc } from '@/lib/format'
import type { GatewayGex, GexRegime, GexSnapshot } from '@/lib/gex'
import { cn } from '@/lib/utils'

const REGIME: Record<GexRegime, { text: string; tone: string }> = {
  positive: { text: 'régimen positivo', tone: 'border-up text-up' },
  negative: { text: 'régimen negativo', tone: 'border-down text-down' },
  neutral: { text: 'régimen neutro', tone: 'border-border text-muted-foreground' },
}

const GAMMA_SOURCE = {
  source: 'gamma de la fuente',
  black_scholes: 'gamma Black-Scholes con la IV de cada contrato',
  mixed: 'gamma de la fuente y Black-Scholes',
} as const

/** Dólares por 1 % en miles de millones, con signo. */
const bn = (usd: string) =>
  `${(Number(usd) / 1e9).toLocaleString('es-ES', { maximumFractionDigits: 2, signDisplay: 'always' })} mil M$`

const px = (p: string | null) => (p === null ? '—' : Number(p).toLocaleString('es-ES'))

/** La nota que acompaña siempre al panel. */
export function GexNote({ assumption }: { assumption?: string }) {
  return (
    <aside aria-label="Aviso del GEX" data-gex-note className="grid gap-1 text-[12px]">
      <p>
        <strong>Estimación, no una señal.</strong>{' '}
        {assumption ??
          'Supone que los dealers están comprados en calls y vendidos en puts; el signo puede estar al revés.'}{' '}
        <a
          href="#academia"
          onClick={() => focusLesson('11.3')}
          className="font-semibold underline underline-offset-2"
        >
          Ver la lección 11.3
        </a>
        .
      </p>
    </aside>
  )
}

function Bars({ s }: { s: GexSnapshot }) {
  const n = s.strikes.length
  if (n === 0) return <p className="text-[12.5px]">La foto no tiene strikes con GEX.</p>
  const W = Math.max(n * 6, 240)
  const H = 140
  const mid = H / 2
  const max = Math.max(...s.strikes.map((k) => Math.abs(Number(k.net_gex))), 1)
  const bw = W / n
  const spotX = s.strikes.findIndex((k) => Number(k.strike) >= Number(s.spot))
  return (
    <div className="overflow-x-auto">
      <svg
        role="img"
        aria-label={`GEX neto por strike, ${n} strikes de ${px(s.strikes[0].strike)} a ${px(s.strikes[n - 1].strike)}; spot ${px(s.spot)}`}
        viewBox={`0 0 ${W} ${H + 14}`}
        className="h-40 w-full min-w-[20rem]"
        preserveAspectRatio="none"
        data-gex-bars
      >
        <line x1={0} x2={W} y1={mid} y2={mid} stroke="var(--chart-grid)" />
        {s.strikes.map((k, i) => {
          const v = Number(k.net_gex)
          const h = (Math.abs(v) / max) * (mid - 4)
          return (
            <rect
              key={k.strike}
              data-strike={k.strike}
              x={i * bw + bw * 0.15}
              width={bw * 0.7}
              y={v >= 0 ? mid - h : mid}
              height={h}
              fill={v >= 0 ? 'var(--chart-up)' : 'var(--chart-down)'}
            >
              <title>{`Strike ${px(k.strike)}: neto ${bn(k.net_gex)} (calls ${bn(k.call_gex)}, puts ${bn(k.put_gex)})`}</title>
            </rect>
          )
        })}
        {spotX >= 0 && (
          <line
            x1={spotX * bw}
            x2={spotX * bw}
            y1={0}
            y2={H}
            stroke="var(--foreground)"
            strokeDasharray="3 3"
            data-gex-spot
          />
        )}
        <text x={2} y={H + 12} fontSize={10} fill="var(--muted-foreground)">
          {px(s.strikes[0].strike)}
        </text>
        <text x={W - 2} y={H + 12} fontSize={10} textAnchor="end" fill="var(--muted-foreground)">
          {px(s.strikes[n - 1].strike)}
        </text>
      </svg>
    </div>
  )
}

/** El panel con una respuesta del gateway. */
export function GexPanel({ data }: { data: GatewayGex }) {
  const s = data.snapshot
  if (s === null)
    return (
      <div className="grid gap-3" data-gex>
        <GexNote assumption={data.assumption} />
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Sin foto de GEX de las últimas {data.max_age_hours} h. La cadena de opciones diferida de
          Cboe se carga a mano antes de la apertura (ADR 0026, opción B): hoy no hay archivo.
        </p>
      </div>
    )
  const r = REGIME[s.regime]
  const rows: [string, string | null, string | null, string | null, string[]][] = [
    [s.underlying, s.zero_gamma, s.call_wall, s.put_wall, s.top_levels],
    ...data.mapped.map(
      (m) =>
        [`${m.target} (base ${m.basis})`, m.zero_gamma, m.call_wall, m.put_wall, m.top_levels] as [
          string,
          string | null,
          string | null,
          string | null,
          string[],
        ],
    ),
  ]
  return (
    <div className="grid gap-3" data-gex>
      <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
        <span
          data-gex-regime={s.regime}
          className={cn('rounded-full border px-2 py-0.5 text-[11px] font-semibold', r.tone)}
        >
          {r.text}
        </span>
        <span className="tabular-nums">GEX total {bn(s.total_gex)} por 1 %</span>
        <span className="text-muted-foreground">· spot {px(s.spot)} (cierre anterior)</span>
      </div>
      <Bars s={s} />
      <div className="overflow-x-auto">
        <table className="w-full min-w-[30rem] text-[12px] tabular-nums" data-gex-levels>
          <caption className="sr-only">Niveles de GEX</caption>
          <thead className="font-mono text-[10.5px] uppercase text-muted-foreground">
            <tr>
              <th scope="col" className="py-1 pr-3 text-left font-normal">
                Dónde
              </th>
              <th scope="col" className="py-1 pr-3 text-left font-normal">
                Zero-gamma
              </th>
              <th scope="col" className="py-1 pr-3 text-left font-normal">
                Call wall
              </th>
              <th scope="col" className="py-1 pr-3 text-left font-normal">
                Put wall
              </th>
              <th scope="col" className="py-1 text-left font-normal">
                Niveles (mayor |GEX|)
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-border">
            {rows.map(([where, z, c, p, top]) => (
              <tr key={where}>
                <th scope="row" className="py-1.5 pr-3 text-left font-semibold">
                  {where}
                </th>
                <td className="py-1.5 pr-3">{px(z)}</td>
                <td className="py-1.5 pr-3">{px(c)}</td>
                <td className="py-1.5 pr-3">{px(p)}</td>
                <td className="py-1.5">{top.map(px).join(' · ') || '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <GexNote assumption={data.assumption} />
      <p className="text-[11px] text-muted-foreground">
        Cadena leída el <time dateTime={s.retrieved_at}>{dateTimeUtc(s.retrieved_at)}</time> ·{' '}
        {s.contracts_used} contratos · {GAMMA_SOURCE[s.gamma_source]} · fuente {s.source}. Vale
        desde la hora de lectura, no antes.
      </p>
    </div>
  )
}
