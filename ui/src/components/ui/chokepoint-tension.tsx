/**
 * Índice de Tensión de Chokepoints (ITC, #1119): el puntaje 0–100 de cada paso que calcula el
 * motor (`/api/v1/chokepoints/tension`), con su banda, el cambio en 24 h, los z de cada componente
 * y la historia de 30 días. La UI solo lo muestra: no calcula nada. Es descriptivo, con
 * incertidumbre, no una señal.
 */
import type {
  ChokepointTension,
  GatewayChokepointTension,
  TensionComponent,
} from '@/lib/chokepoints-contracts'
import { useTension } from '@/lib/chokepoints-api'
import { bandColor, bandLabel } from '@/lib/tension-style'
import { dateTimeUtc, decimal, signed } from '@/lib/format'
import { cn } from '@/lib/utils'

const fmt = (n: number, digits = 1) => decimal(n.toFixed(digits))
const fmtSigned = (n: number, digits = 1) => signed(n.toFixed(digits))

/** Historia en una línea chica: solo dibuja los puntos que manda el motor. */
function Spark({ c, color }: { c: ChokepointTension; color: string }) {
  const pts = c.history
  const w = 84
  const h = 22
  const coords = pts
    .map((p, i) =>
      p.score === null
        ? null
        : `${((i / Math.max(1, pts.length - 1)) * w).toFixed(1)},${(h - (p.score / 100) * h).toFixed(1)}`,
    )
    .filter((x): x is string => x !== null)
  if (coords.length < 2) return <span className="text-[11px] text-muted-foreground">—</span>
  return (
    <svg
      width={w}
      height={h}
      viewBox={`0 0 ${w} ${h}`}
      role="img"
      aria-label={`Historia de ${pts.length} días del índice de ${c.name}`}
    >
      <polyline points={coords.join(' ')} fill="none" stroke={color} strokeWidth={1.4} />
    </svg>
  )
}

const PARTS = [
  ['transits', 'Tránsitos'],
  ['ais', 'AIS'],
  ['conflict', 'Conflicto'],
] as const

function parts(c: ChokepointTension) {
  const z = (x: TensionComponent) => (x ? `z ${fmtSigned(x.z, 2)}` : 'sin dato')
  return PARTS.map(([k, label]) => `${label} ${z(c.components[k])}`).join(' · ')
}

/** Lista del ITC: completa en Energía, compacta en la Sala de Situación. */
export function TensionList({
  data,
  compact = false,
}: {
  data: GatewayChokepointTension
  compact?: boolean
}) {
  return (
    <ul className="grid gap-1.5" data-tension-list>
      {data.chokepoints.map((c) => {
        const color = bandColor(data, c.band)
        return (
          <li
            key={c.chokepoint_id}
            data-tension-band={c.band}
            className={cn(
              'grid gap-0.5 text-[12.5px]',
              !compact && 'border-b border-border pb-1.5',
            )}
          >
            <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
              <span className="font-semibold">{c.name}</span>
              <span className="inline-flex shrink-0 items-center gap-2 tabular-nums">
                {!compact && <Spark c={c} color={color} />}
                <span className="font-semibold">{c.score === null ? '—' : fmt(c.score)}</span>
                <span className="inline-flex items-center gap-1">
                  <span aria-hidden className="size-2 rounded-full" style={{ background: color }} />
                  {bandLabel(c.band)}
                </span>
                {c.change_24h !== null && (
                  <span className="text-[11px] text-muted-foreground">
                    {fmtSigned(c.change_24h)} en 24 h
                  </span>
                )}
              </span>
            </div>
            {!compact && <span className="text-[11px] text-muted-foreground">{parts(c)}</span>}
          </li>
        )
      })}
    </ul>
  )
}

/** Panel de Energía con el ITC, su método y su aviso de incertidumbre. */
export function TensionPanel() {
  const remote = useTension()
  return (
    <section aria-labelledby="tension-title" className="grid gap-2" data-tension-panel>
      <h3
        id="tension-title"
        className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
      >
        Índice de Tensión de Chokepoints (0–100)
      </h3>
      {remote.status === 'ok' ? (
        <>
          <TensionList data={remote.data} />
          <p className="text-[11px] text-muted-foreground">
            Pesos: tránsitos {fmt(remote.data.method.weights.transits, 2)}, AIS{' '}
            {fmt(remote.data.method.weights.ais, 2)}, conflicto{' '}
            {fmt(remote.data.method.weights.conflict, 2)}; cada componente llega a su máximo con |z|
            = {fmt(remote.data.method.z_full)} contra el pasado del mismo paso. Al{' '}
            {dateTimeUtc(remote.data.as_of)}. {remote.data.uncertainty} Fuentes:{' '}
            {remote.data.sources.transits}; {remote.data.sources.ais};{' '}
            {remote.data.sources.conflict}.
          </p>
        </>
      ) : (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          {remote.status === 'loading'
            ? 'Pidiendo el índice de tensión al gateway…'
            : 'Sin conexión con el gateway: el índice de tensión no está.'}
        </p>
      )}
    </section>
  )
}
