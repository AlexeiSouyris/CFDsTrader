/**
 * Lección 0.3 (#925): las paradas del recorrido por los candados, del catálogo y del progreso del
 * motor. Solo ordena lo que llega: no decide qué está abierto.
 */
import type { AcademyCatalog, AcademyProgress, Lesson } from '@/lib/academy-contracts'

export type Stop = {
  lesson: Lesson
  tools: { id: string; name: string; unlocked: boolean; byHand: boolean }[]
}

/** Las paradas del recorrido: una por lección que abre algo, en el orden del temario. */
export function tourStops(catalog: AcademyCatalog, progress: AcademyProgress): Stop[] {
  const state = new Map(progress.tools.map((t) => [t.tool_id, t]))
  return catalog.levels
    .flatMap((l) => l.lessons)
    .map((lesson) => ({
      lesson,
      tools: catalog.tools
        .filter((t) => t.lesson_id === lesson.id)
        .map((t) => ({
          id: t.id,
          name: t.name,
          unlocked: state.get(t.id)?.unlocked ?? false,
          byHand: state.get(t.id)?.by === 'override',
        })),
    }))
    .filter((s) => s.tools.length > 0)
}
