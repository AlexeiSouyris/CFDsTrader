/**
 * Los interactivos de las lecciones (#925): lección → widget. La Academia lo muestra en la parte
 * «Interactivo» de la lección. Cada widget vive en su archivo (`widget-<nombre>.tsx`, o en
 * `components/academy-widgets/` los que piden cálculos al motor con `lib/academy-tools.ts`) y se carga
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
  '2.1': lazy(() =>
    import('@/components/ui/widget-spread').then((m) => ({ default: m.SpreadWidget })),
  ),
  '2.2': lazy(() =>
    import('@/components/ui/widget-funding').then((m) => ({ default: m.FundingWidget })),
  ),
  '2.3': lazy(() =>
    import('@/components/ui/widget-news-fill').then((m) => ({ default: m.NewsFillWidget })),
  ),
  '4.1': lazy(() =>
    import('@/components/ui/widget-pivots').then((m) => ({ default: m.PivotsWidget })),
  ),
  '4.3': lazy(() =>
    import('@/components/ui/widget-trend').then((m) => ({ default: m.TrendWidget })),
  ),
  '5.2': lazy(() =>
    import('@/components/academy-widgets/sweep-replay').then((m) => ({ default: m.SweepReplay })),
  ),
  '5.4': lazy(() =>
    import('@/components/academy-widgets/fvg-placebo').then((m) => ({ default: m.FvgPlacebo })),
  ),
  '6.1': lazy(() =>
    import('@/components/academy-widgets/atr-period').then((m) => ({ default: m.AtrPeriod })),
  ),
  '6.3': lazy(() =>
    import('@/components/academy-widgets/daily-vol').then((m) => ({ default: m.DailyVolTable })),
  ),
  '7.1': lazy(() =>
    import('@/components/academy-widgets/r-converter').then((m) => ({ default: m.RConverter })),
  ),
  '7.4': lazy(() =>
    import('@/components/academy-widgets/losing-streak').then((m) => ({ default: m.LosingStreak })),
  ),
  '10.2': lazy(() =>
    import('@/components/academy-widgets/pre-registration').then((m) => ({
      default: m.PreRegistration,
    })),
  ),
  '10.5': lazy(() =>
    import('@/components/academy-widgets/trend-r016').then((m) => ({ default: m.TrendR016 })),
  ),
}
