/**
 * Tipos de los contratos del replay de la Academia (#720) para la UI: `replay_session.v1`,
 * `replay_step.v1`, `replay_mark.v1`, `replay_order.v1`, `replay_flow_answer.v1` (#981) y `exam_result.v1` de `contracts/`. Son la misma forma del contrato. Las velas no traen la fecha real (día de la sesión y hora UTC): se
 * revela recién en `exam_result.v1`. Precios como texto decimal.
 */
import type { LevelKind } from '@/lib/widget-session-flow-api'

type Decimal = string
type Utc = string

export type ReplayKind = 'practice' | 'levels' | 'trades' | 'pivots' | 'bruni' | 'flow' | 'vwap'

/** Una vela cerrada sin su fecha real. */
export type ReplayBar = {
  index: number
  /** día de la sesión (1 = el de la primera vela), en días UTC */
  day: number
  /** hora UTC del inicio de la vela, HH:MM */
  time: string
  open: Decimal
  high: Decimal
  low: Decimal
  close: Decimal
}

export type ReplayRules = {
  trades_per_exam: number
  /** pivotes marcados como mínimo en un examen de pivotes (#800); omitido en sesiones viejas */
  pivots_per_exam?: number
  /** velas juzgadas como mínimo en un examen de Bruni (#968); omitido en sesiones viejas */
  judgements_per_exam?: number
  /** toques del motor como mínimo en un examen de flujo (#981); omitido en sesiones viejas */
  flow_touches_per_exam?: number
  /** examen VWAP (#1089): setups del motor como mínimo (provisorio) */
  vwap_setups_per_exam?: number
  level_tolerance_atr: Decimal
  stop_min_atr: Decimal
  stop_max_atr: Decimal
  max_risk_pct: Decimal
  provisional: boolean
}

/** `replay_session.v1` (`POST /api/v1/academy/replay`). */
export type ReplaySession = {
  session_id: string
  kind: ReplayKind
  lesson_id: string | null
  seed: string
  instrument_id: string
  timeframe: '15m' | '1h'
  source: 'futures' | 'ig'
  warmup_bars: number
  exam_bars: number
  cursor: number
  bars: ReplayBar[]
  /** solo en un examen de flujo (#981) */
  flow?: FlowView
  /** solo en un examen VWAP (#1089) */
  vwap?: VwapExamView
  rules: ReplayRules
}

/** Un nivel de sesión ya formado, con la primera vela que lo puede tocar. */
export type FlowLevel = { kind: LevelKind; price: Decimal; from_index: number }

/** El flujo ESTIMADO de una vela visible (no es el delta real). */
export type FlowBarView = { index: number; est_delta: Decimal | null; cum_delta: Decimal | null }

/** `replay_session.v1#/$defs/flow`: lo que calculó el motor con las velas hasta el cursor. */
export type FlowView = {
  params: {
    touch_tolerance_atr: Decimal
    exhaustion_bars: number
    pivot_strength: number
    atr_period: number
  }
  /** todos los niveles formados hasta el cierre de la vela del cursor */
  levels: FlowLevel[]
  /** al abrir, todas las velas visibles; en un paso, solo las nuevas */
  bars: FlowBarView[]
  /** la vela del cursor si el motor la marca como toque y espera respuesta */
  pending_touch: number | null
}

export type ExhaustionRead = 'sellers' | 'buyers' | 'none'
export type DivergenceRead = 'bearish' | 'bullish' | 'none'

/** `replay_flow_answer.v1#/$defs/request` (`POST /replay/{id}/flow`, #981). */
export type FlowAnswerRequest = {
  level: LevelKind
  exhaustion: ExhaustionRead
  divergence: DivergenceRead
}

/** `replay_flow_answer.v1`: la respuesta guardada en el toque `bar_index` (no dice si acertó). */
export type FlowAnswer = FlowAnswerRequest & { answer_id: number; bar_index: number }

/** `exam_result.v1#/properties/flow` (#981): cada toque del motor contra la respuesta. */
export type FlowGrade = {
  touches: number
  answered: number
  correct: number
  score_pct: Decimal | null
  items: {
    bar_index: number
    touched: LevelKind[]
    exhaustion: ExhaustionRead
    divergence: DivergenceRead
    answer: FlowAnswer | null
    level_ok: boolean
    exhaustion_ok: boolean
    divergence_ok: boolean
  }[]
}

/** El VWAP de una vela visible que mandó el motor (null en el calentamiento o fuera de sesión). */
export type VwapBarView = {
  index: number
  vwap: Decimal | null
  sd: Decimal | null
  upper: Decimal[]
  lower: Decimal[]
}

/** `replay_session.v1#/$defs/vwap` (#1089): lo que calculó el motor con las velas hasta el cursor. */
export type VwapExamView = {
  params: {
    bands: Decimal[]
    band_sigma: Decimal
    target_tolerance_atr: Decimal
    touch_tolerance_atr: Decimal
    atr_period: number
  }
  levels: FlowLevel[]
  /** al abrir, todas las velas visibles; en un paso, solo las nuevas */
  bars: VwapBarView[]
}

export type FadeSide = 'short' | 'long'

/** `replay_vwap_answer.v1#/$defs/request` (`POST /replay/{id}/vwap`, #1089). */
export type VwapAnswerRequest = { side: FadeSide; target: Decimal }

/** `replay_vwap_answer.v1`: la marca guardada en la vela `bar_index` (no dice si acertó). */
export type VwapAnswer = VwapAnswerRequest & { answer_id: number; bar_index: number }

/** `exam_result.v1#/properties/vwap` (#1089). */
export type VwapGrade = {
  setups: number
  answered: number
  correct: number
  false_marks: number
  score_pct: Decimal | null
  items: {
    bar_index: number
    setup: FadeSide[]
    vwap: Decimal | null
    answer: VwapAnswer | null
    side_ok: boolean
    target_ok: boolean
  }[]
}

/** `replay_session.v1#/$defs/request`. */
export type SessionRequest = { kind: ReplayKind; lesson_id?: string; seed?: string }

/** `replay_step.v1` (`POST /api/v1/academy/replay/{id}/step`): solo las velas nuevas. */
export type ReplayStep = {
  session_id: string
  cursor: number
  bars: ReplayBar[]
  done: boolean
  /** solo en un examen de flujo (#981): el cursor se para en el próximo toque */
  flow?: FlowView
  /** solo en un examen VWAP (#1089) */
  vwap?: VwapExamView
}

/** level: soporte o resistencia; pivot_high / pivot_low: máximo o mínimo local en una vela. */
export type MarkKind = 'level' | 'pivot_high' | 'pivot_low'

/** `replay_mark.v1#/$defs/request` (`POST /replay/{id}/marks`); el cursor lo pone el motor. */
export type MarkRequest = { kind: MarkKind; price: Decimal; bar_index?: number }

/** `replay_mark.v1`: la marca como la guardó el motor. */
export type ReplayMark = {
  mark_id: number
  kind: MarkKind
  price: Decimal
  bar_index: number | null
  cursor: number
}

/** `replay_order.v1#/$defs/request` (`POST /replay/{id}/orders`): stop y objetivo pueden faltar. */
export type OrderRequest = {
  side: 'long' | 'short'
  stop?: Decimal
  target?: Decimal
  risk_pct: Decimal
  plan: string
}

/** `replay_order.v1`: decidida al cierre de la vela `cursor`, entra en la apertura siguiente. */
export type ReplayOrder = {
  order_id: number
  side: 'long' | 'short'
  stop: Decimal | null
  target: Decimal | null
  risk_pct: Decimal
  plan: string
  cursor: number
}

/** Una regla de proceso: cumplida o no (`exam_result.v1#/$defs/rule`). */
export type ExamRule = {
  rule:
    | 'stop_present'
    | 'stop_side'
    | 'stop_in_range'
    | 'risk_within_limit'
    | 'plan_written'
    | 'one_position'
    | 'enough_trades'
    | 'level_precision'
    | 'enough_pivots'
    | 'pivot_precision'
    | 'enough_judgements'
    | 'judgement_accuracy'
    | 'enough_touches'
    | 'flow_score'
    | 'enough_setups'
    | 'vwap_score'
  passed: boolean
}

/** Una marca de pivote calificada: acierta, adelantada (antes de la confirmación) o sin pivote. */
export type PivotMarkGrade = {
  mark_id: number
  status: 'hit' | 'early' | 'miss'
  /** la vela de confirmación del pivote del motor; null en `miss` */
  confirmed_at: number | null
}

/** `exam_result.v1#/properties/pivots` (#800): las marcas contra los pivotes confirmados del motor. */
export type PivotGrade = {
  strength: number
  marked: number
  hits: number
  early: number
  engine: number
  covered: number
  precision_pct: Decimal | null
  coverage_pct: Decimal | null
  marks: PivotMarkGrade[]
  engine_pivots: { bar_index: number; kind: 'pivot_high' | 'pivot_low'; confirmed_at: number }[]
}

/** Qué se juzga en la práctica de Bruni (`replay_judgement.v1#/$defs/key`, #968). */
export type JudgementKey =
  | 'structure'
  | 'displacement'
  | 'value_area_return'
  | 'close_beyond_previous'
  | 'close_beyond_value_area'
  | 'volume'
  | 'setup'

/** `replay_judgement.v1#/$defs/request`. */
export type JudgementRequest = {
  side: 'long' | 'short'
  answers: Partial<Record<JudgementKey, boolean>>
}

/** `replay_judgement.v1`. */
export type ReplayJudgement = JudgementRequest & { judgement_id: number; cursor: number }

/** El bloque `bruni` de `exam_result.v1`. */
export type BruniGrade = {
  judged: number
  counted: number
  correct: number
  accuracy_pct: Decimal | null
  judgements: {
    judgement_id: number
    cursor: number
    side: 'long' | 'short'
    answers: {
      key: JudgementKey
      answer: boolean
      engine: 'met' | 'not_met' | 'no_data' | 'not_applicable'
      correct: boolean | null
    }[]
  }[]
}

/** Lo que pasó con una entrada; los R son null sin stop (sin stop no hay R). */
export type Outcome = {
  entry_index: number
  entry_price: Decimal
  exit_index: number
  exit_price: Decimal
  exit: 'stop' | 'stop_gap' | 'target' | 'end'
  r_gross: Decimal | null
  costs_r: Decimal | null
  r_net: Decimal | null
}

/** `exam_result.v1` (`POST /replay/{id}/finish`): proceso, niveles, R y recién ahí la fecha. */
export type ExamResult = {
  session_id: string
  kind: ReplayKind
  lesson_id: string | null
  catalog_version: string
  /** null en una práctica (sin nota) */
  passed: boolean | null
  rules: ExamRule[]
  trades: { order_id: number; rules: ExamRule[]; outcome: Outcome | null }[]
  levels: {
    marked: number
    engine: number
    matched_marks: number
    covered_levels: number
    precision_pct: Decimal | null
    coverage_pct: Decimal | null
    tolerance: Decimal
    engine_levels: Decimal[]
  } | null
  /** null u omitido si no hubo marcas de pivotes y la sesión no es de pivotes (#800) */
  pivots?: PivotGrade | null
  /** los juicios de las reglas de Bruni contra la lente del motor (#968) */
  bruni?: BruniGrade
  /** solo en un examen de flujo (#981) */
  flow?: FlowGrade
  /** solo en un examen VWAP (#1089) */
  vwap?: VwapGrade
  revealed: {
    instrument_id: string
    timeframe: '15m' | '1h'
    source: 'futures' | 'ig'
    first_bar_at: Utc
    last_bar_at: Utc
  }
  graded_at: Utc
}
