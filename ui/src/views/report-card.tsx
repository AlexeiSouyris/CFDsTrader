/**
 * La tarjeta y la cifra de resumen de los informes de Backtest y Performance (#286, #872). Solo
 * presentación: lo que muestran llega hecho del motor.
 */
import type { ReactNode } from 'react'

import { cn } from '@/lib/utils'

export function Card({
  title,
  aside,
  children,
  className,
}: {
  title?: ReactNode
  aside?: ReactNode
  children: ReactNode
  className?: string
}) {
  // Con título, una sección del informe (#641): regla fina arriba, sin caja. Sin título (las
  // cifras de resumen), una tarjeta: los resúmenes y resultados sí van en tarjeta (#625).
  return (
    <section
      className={cn(
        'relative min-w-0',
        title ? 'border-t border-foreground/70 pt-3' : 'panel rounded-section p-4',
        className,
      )}
    >
      {title && (
        <header className="mb-3 flex flex-wrap items-baseline justify-between gap-2">
          <h2 className="text-[14px] font-bold">{title}</h2>
          {aside && <span className="text-[11px] text-muted-foreground">{aside}</span>}
        </header>
      )}
      {children}
    </section>
  )
}

export function Kpi({
  label,
  value,
  detail,
}: {
  label: ReactNode
  value: ReactNode
  detail: string
}) {
  return (
    <Card className="flex min-h-28 flex-col justify-between gap-2">
      <span className="text-[11px] leading-tight font-bold text-muted-foreground">{label}</span>
      <strong className="text-[clamp(22px,2.4vw,30px)] leading-none font-extrabold tracking-[-0.04em] whitespace-nowrap tabular-nums">
        {value}
      </strong>
      <span className="text-[10.5px] leading-snug text-muted-foreground">{detail}</span>
    </Card>
  )
}
