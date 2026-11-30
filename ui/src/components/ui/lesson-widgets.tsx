/**
 * Los interactivos de las lecciones (#925): lección → widget. La Academia lo muestra en la parte
 * «Interactivo» de la lección. Cada widget vive en su archivo (`widget-<nombre>.tsx`) y se carga
 * recién cuando se abre su lección. Un widget no calcula lógica de trading: lo que necesita lo
 * calcula el motor y llega por el gateway, con su contrato (CLAUDE.md §1).
 *
 * Para sumar uno: una línea acá con el id de la lección (orden por lección, así dos ramas que
 * agregan widgets no chocan).
 */
import { lazy, type ComponentType, type LazyExoticComponent } from 'react'

type Widget = LazyExoticComponent<ComponentType>

export const LESSON_WIDGETS: Readonly<Record<string, Widget>> = {
  '0.3': lazy(() => import('@/components/ui/widget-tour').then((m) => ({ default: m.TourWidget }))),
  '1.2': lazy(() =>
    import('@/components/ui/widget-long-short').then((m) => ({ default: m.LongShortWidget })),
  ),
}
