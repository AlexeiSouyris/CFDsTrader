/**
 * Los interactivos de las lecciones (#925): lección → widget. La Academia lo muestra en la parte
 * «Interactivo» de la lección. Todos viven en esta carpeta (`components/academy-widgets/`, uno por
 * archivo, unificada en #956) y se cargan recién cuando se abre su lección. Un widget no calcula lógica de trading: lo que necesita lo
 * calcula el motor y llega por el gateway, con su contrato (CLAUDE.md §1).
 *
 * Para sumar uno: una línea acá con el id de la lección (orden por lección, así dos ramas que
 * agregan widgets no chocan).
 */
import { lazy, type ComponentType, type LazyExoticComponent } from 'react'

type Widget = LazyExoticComponent<ComponentType>

export const LESSON_WIDGETS: Readonly<Record<string, Widget>> = {
  '0.3': lazy(() =>
    import('@/components/academy-widgets/tour').then((m) => ({ default: m.TourWidget })),
  ),
  '1.2': lazy(() =>
    import('@/components/academy-widgets/long-short').then((m) => ({ default: m.LongShortWidget })),
  ),
  '2.1': lazy(() =>
    import('@/components/academy-widgets/spread').then((m) => ({ default: m.SpreadWidget })),
  ),
  '2.2': lazy(() =>
    import('@/components/academy-widgets/funding').then((m) => ({ default: m.FundingWidget })),
  ),
  '2.3': lazy(() =>
    import('@/components/academy-widgets/news-fill').then((m) => ({ default: m.NewsFillWidget })),
  ),
  '4.1': lazy(() =>
    import('@/components/academy-widgets/pivots').then((m) => ({ default: m.PivotsWidget })),
  ),
  '4.3': lazy(() =>
    import('@/components/academy-widgets/trend').then((m) => ({ default: m.TrendWidget })),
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
  '11.5': lazy(() =>
    import('@/components/academy-widgets/session-levels').then((m) => ({
      default: m.SessionLevelsReplay,
    })),
  ),
  '11.7': lazy(() =>
    import('@/components/academy-widgets/level-flow').then((m) => ({
      default: m.LevelFlowExercise,
    })),
  ),
  '11.8': lazy(() =>
    import('@/components/academy-widgets/vwap-fade').then((m) => ({
      default: m.VwapFadeStepper,
    })),
  ),
  '13.1': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni131 })),
  ),
  '13.2': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni132 })),
  ),
  '13.3': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni133 })),
  ),
  '13.4': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni134 })),
  ),
  '13.5': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni135 })),
  ),
  '13.6': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni136 })),
  ),
  '13.7': lazy(() =>
    import('@/components/academy-widgets/bruni-walkthrough').then((m) => ({ default: m.Bruni137 })),
  ),
}
