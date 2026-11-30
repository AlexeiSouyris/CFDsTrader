/**
 * Lección 0.3 (#925): el recorrido por los candados de la Terminal. Cada herramienta con candado,
 * en el orden en que se abren: qué lección la abre, qué se aprende antes (el objetivo de esa
 * lección) y si ya está abierta. Todo sale del catálogo y del progreso del motor; la UI solo los
 * ordena. Una parada por vez, con «Anterior» y «Siguiente».
 */
import { ArrowRight, ChevronLeft, ChevronRight, Lock, LockOpen } from 'lucide-react'
import { useState } from 'react'

import { useAcademy } from '@/lib/academy-api'
import { focusLesson } from '@/lib/academy-locks'
import { tourStops } from '@/lib/academy-tour'
import { cn } from '@/lib/utils'

export function TourWidget() {
  const academy = useAcademy()
  const [at, setAt] = useState(0)
  if (academy.status !== 'ok')
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        {academy.status === 'loading'
          ? 'Pidiendo los candados al motor…'
          : 'Sin el motor no hay candados para recorrer.'}
      </p>
    )
  const stops = tourStops(academy.catalog, academy.progress)
  const stop = stops[Math.min(at, stops.length - 1)]
  if (!stop) return <p className="text-[12.5px]">El catálogo no tiene herramientas con candado.</p>
  const i = stops.indexOf(stop)
  const total = stops.reduce((n, s) => n + s.tools.length, 0)
  const open = stops.reduce((n, s) => n + s.tools.filter((t) => t.unlocked).length, 0)
  const { lesson, tools } = stop
  const nav =
    'inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface disabled:opacity-40 sm:min-h-8'
  return (
    <div className="grid gap-2">
      <p className="max-w-[68ch] text-[12.5px] leading-relaxed">
        Así se ve la Terminal al empezar: cada herramienta tiene un candado que dice qué lección lo
        abre. Lo que se aprende en esa lección es lo que hace falta para usar bien la herramienta.{' '}
        <span className="font-mono font-semibold">
          {open} / {total}
        </span>{' '}
        abiertas.
      </p>
      <section
        aria-label="Recorrido por los candados"
        aria-roledescription="recorrido"
        className="panel grid min-h-36 content-start gap-1.5 rounded-section px-2.5 py-2"
      >
        <p aria-live="polite" className="font-mono text-[11px] text-muted-foreground">
          Parada {i + 1} de {stops.length} · lección {lesson.id}
        </p>
        <ul className="grid gap-0.5">
          {tools.map((t) => {
            const Icon = t.unlocked ? LockOpen : Lock
            return (
              <li
                key={t.id}
                data-tour-tool={t.id}
                className="flex flex-wrap items-center gap-x-1.5 text-[12.5px]"
              >
                <Icon
                  aria-hidden="true"
                  className={cn(
                    'size-3.5 shrink-0',
                    t.unlocked ? 'text-accent' : 'text-muted-foreground',
                  )}
                />
                <span className="font-semibold">{t.name}</span>
                <span className="text-[11px] text-muted-foreground">
                  {!t.unlocked ? 'bloqueada' : t.byHand ? 'abierta a mano' : 'abierta'}
                </span>
              </li>
            )
          })}
        </ul>
        <p className="max-w-[68ch] text-[12px] text-muted-foreground">
          <span className="font-semibold text-foreground">
            Se abre en la lección <span className="font-mono">{lesson.id}</span> · {lesson.title}.
          </span>{' '}
          Antes de usarla aprendés: {lesson.objective}
        </p>
        <a
          href="#academia"
          onClick={() => focusLesson(lesson.id)}
          className="inline-flex items-center gap-1 justify-self-start text-[12px] font-semibold underline underline-offset-2"
        >
          Ir a la lección {lesson.id}
          <ArrowRight aria-hidden="true" className="size-3.5" />
        </a>
      </section>
      <div className="flex gap-2">
        <button type="button" disabled={i === 0} onClick={() => setAt(i - 1)} className={nav}>
          <ChevronLeft aria-hidden="true" className="size-3.5" />
          Anterior
        </button>
        <button
          type="button"
          disabled={i === stops.length - 1}
          onClick={() => setAt(i + 1)}
          className={nav}
        >
          Siguiente
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </button>
      </div>
    </div>
  )
}
