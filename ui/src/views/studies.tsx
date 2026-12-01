/**
 * Estudios (#1031): estudios descriptivos del pasado que calcula el motor. Ninguno es un
 * pronóstico ni una señal, y ninguno es una prueba de hipótesis: no votan. Al final, las
 * probabilidades de mercados de predicción (#1131): informativas, no asesoramiento.
 */
import { CorrelationPanel } from '@/components/ui/correlation-panel'
import { EventStudyPanel } from '@/components/ui/event-study-panel'
import { PredictionMarketsPanel } from '@/components/ui/prediction-markets-panel'
import { SeasonalityPanel } from '@/components/ui/seasonality-panel'

export function StudiesView() {
  return (
    <div data-section="estudios" className="grid min-w-0 gap-3">
      <section className="panel relative min-w-0 rounded-section p-4">
        <SeasonalityPanel />
      </section>
      <section className="panel relative min-w-0 rounded-section p-4">
        <EventStudyPanel />
      </section>
      <section className="panel relative min-w-0 rounded-section p-4">
        <CorrelationPanel />
      </section>
      <section className="panel relative min-w-0 rounded-section p-4">
        <PredictionMarketsPanel />
      </section>
    </div>
  )
}
