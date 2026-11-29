/**
 * Pestaña Performance (#286): resumen general de la simulación. El fondo y sus estadísticas, paper
 * vs backtest, aprendizaje y modelo. Las corridas de backtest tienen su apartado propio (#872,
 * `views/backtest.tsx`): acá solo hay un enlace.
 *
 * **No calcula nada** (CLAUDE.md §1): las cifras llegan del motor y se muestran tal cual.
 *
 * El fondo llega del motor (`GET /api/v1/fund`, `fund_summary.v1`, #312); sin gateway, el de
 * ejemplo, marcado así. No se inventan contratos: los tipos son los de `contracts/`.
 */
import { AnimatedNumber } from '@/components/ui/animated-number'
import { Term } from '@/components/ui/term'
import { dateTimeUtc, decimal } from '@/lib/format'
import { currencySign, useFund } from '@/lib/fund-api'
import { LearningSection, MlExperimentsSection, PaperVsBacktestSection } from '@/views/phase8'
import { Card, Kpi } from '@/views/report-card'

const members = (n: number) => `${n} ${n === 1 ? 'miembro' : 'miembros'}`

const link =
  'mt-3 inline-flex min-h-6 items-center rounded-sm text-[12px] font-bold text-muted-foreground underline-offset-4 hover:text-foreground hover:underline'

export function PerformanceView({ onOpen }: { onOpen: (view: string) => void }) {
  const { summary: fund, live: fundLive } = useFund()
  return (
    <div className="grid gap-3">
      <p className="max-w-3xl text-[13px] text-muted-foreground">
        Cómo le va a la <strong className="text-foreground">simulación (paper)</strong>: el fondo,
        la comparación con el backtest, el aprendizaje y el modelo. Son resultados del pasado, no
        promesas: no anticipan lo que va a pasar.
      </p>

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Kpi
          label={<Term id="nav">Valor de la unidad</Term>}
          value={<AnimatedNumber value={fund.nav} format={(v) => decimal(v, 4)} />}
          detail={
            fund.valued_at
              ? `liquidación del ${dateTimeUtc(fund.valued_at)}${fundLive ? '' : ' (ejemplo)'}`
              : 'sin liquidaciones todavía'
          }
        />
        <Kpi
          label="Valor del fondo"
          value={
            <>
              <AnimatedNumber value={fund.total_value} format={decimal} />{' '}
              {currencySign(fund.currency)}
            </>
          }
          detail={`${members(fund.members.length)}, simulación${fundLive ? '' : ' (ejemplo)'}`}
        />
      </div>

      <div className="grid gap-3 lg:grid-cols-2">
        <Card title="Fondo" aside={fundLive ? 'simulación, del motor' : 'simulación (ejemplo)'}>
          <p className="text-[12.5px] text-muted-foreground">
            {fund.members.length === 0 ? (
              'Todavía no hay aportes liquidados: el fondo no tiene unidades emitidas.'
            ) : (
              <>
                {decimal(fund.total_units)} unidades a {decimal(fund.nav, 4)}{' '}
                {currencySign(fund.currency)} cada una, repartidas entre{' '}
                {members(fund.members.length)}.
              </>
            )}
          </p>
          <button type="button" onClick={() => onOpen('fondo')} className={link}>
            Ver el fondo y cada miembro →
          </button>
        </Card>
        <Card title="Corridas de backtest">
          <p className="text-[12.5px] text-muted-foreground">
            Las corridas guardadas, su detalle y las estadísticas de la última tienen su apartado
            propio.
          </p>
          <button type="button" onClick={() => onOpen('backtest')} className={link}>
            Ver las corridas en Backtest →
          </button>
        </Card>
      </div>

      <PaperVsBacktestSection />
      <LearningSection />
      <MlExperimentsSection />
    </div>
  )
}
