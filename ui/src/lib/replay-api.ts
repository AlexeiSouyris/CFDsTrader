/**
 * El replay de la Academia desde el gateway (#723, #772):
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/academy/replay` | `replay_session.v1#/$defs/request` → `replay_session.v1` |
 * | `POST /api/v1/academy/replay/{id}/step` | `replay_step.v1#/$defs/request` → `replay_step.v1` |
 * | `POST /api/v1/academy/replay/{id}/marks` | `replay_mark.v1#/$defs/request` → `replay_mark.v1` (#773) |
 * | `POST /api/v1/academy/replay/{id}/orders` | `replay_order.v1#/$defs/request` → `replay_order.v1` (#791) |
 * | `POST /api/v1/academy/replay/{id}/judgements` | `replay_judgement.v1` (#968) |
 * | `POST /api/v1/academy/replay/{id}/lens` | → `bruni_lens.v1` hasta el cursor, sin fechas (#968) |
 * | `POST /api/v1/academy/replay/{id}/flow` | `replay_flow_answer.v1#/$defs/request` → `replay_flow_answer.v1` (#981) |
 * | `POST /api/v1/academy/replay/{id}/finish` | → `exam_result.v1` (#790; la sesión se cierra) |
 *
 * El cursor vive en el motor: la UI pide «avanzar N» y dibuja solo las velas que vuelven. No hay
 * forma de pedir una vela posterior al cursor ni la fecha real antes de terminar. Las sesiones
 * viven en la memoria del gateway (la más vieja se cierra al llenarse).
 */
import { postJson } from '@/lib/academy-api'
import type { BruniLens } from '@/lib/bruni-lens'
import type {
  ExamResult,
  JudgementRequest,
  ReplayJudgement,
  FlowAnswer,
  FlowAnswerRequest,
  FlowView,
  MarkRequest,
  OrderRequest,
  ReplayBar,
  ReplayMark,
  ReplayOrder,
  ReplaySession,
  ReplayStep,
  SessionRequest,
} from '@/lib/replay-contracts'

const BASE = '/api/v1/academy/replay'
const session = (id: string) => `${BASE}/${encodeURIComponent(id)}`

/** La sesión que se está viendo: las velas recibidas, el cursor y si llegó al final. */
export type Live = {
  session: ReplaySession
  bars: ReplayBar[]
  cursor: number
  done: boolean
  /** las marcas y entradas tal como las devolvió el motor */
  marks: ReplayMark[]
  orders: ReplayOrder[]
  /** examen de flujo (#981): niveles, flujo de todas las velas recibidas y el toque pendiente */
  flow: FlowView | null
  /** las respuestas en los toques, tal como las devolvió el motor */
  answers: FlowAnswer[]
  /** la calificación del motor, al terminar (#790) */
  result: ExamResult | null
}

/** La sesión abierta sigue al volver a la vista (vive en el gateway hasta que se cierre). */
export let kept: Live | null = null
export const keep = (l: Live | null) => {
  kept = l
}

export const openReplay = (req: SessionRequest) => postJson<ReplaySession>(BASE, req)

/** Una sesión recién abierta: el calentamiento que mandó el motor, sin marcas ni nota. */
export const fresh = (s: ReplaySession): Live => ({
  session: s,
  bars: s.bars,
  cursor: s.cursor,
  done: false,
  marks: [],
  orders: [],
  flow: s.flow ?? null,
  answers: [],
  result: null,
})

export const stepReplay = (id: string, bars: number) =>
  postJson<ReplayStep>(`${session(id)}/step`, { bars })

export const markReplay = (id: string, req: MarkRequest) =>
  postJson<ReplayMark>(`${session(id)}/marks`, req)

export const orderReplay = (id: string, req: OrderRequest) =>
  postJson<ReplayOrder>(`${session(id)}/orders`, req)

export const judgeReplay = (id: string, req: JudgementRequest) =>
  postJson<ReplayJudgement>(`${session(id)}/judgements`, req)

export const lensReplay = (id: string) => postJson<BruniLens>(`${session(id)}/lens`, {})
export const answerFlow = (id: string, req: FlowAnswerRequest) =>
  postJson<FlowAnswer>(`${session(id)}/flow`, req)

export const finishReplay = (id: string) => postJson<ExamResult>(`${session(id)}/finish`, {})

/**
 * Suma las velas nuevas de un paso a las que ya se ven, por su número: una vela repetida no se
 * duplica. No calcula nada: solo junta lo que mandó el motor.
 */
export function withStep(bars: ReplayBar[], step: ReplayStep): ReplayBar[] {
  const last = bars.at(-1)?.index ?? -1
  return [...bars, ...step.bars.filter((b) => b.index > last)]
}

/** «día 2 · 14:30»: la vela sin su fecha real (día de la sesión y hora UTC del inicio). */
export const barLabel = (b: ReplayBar) => `día ${b.day} · ${b.time}`

/**
 * Junta el flujo de un paso (#981) con el que ya se tiene: los niveles y el toque pendiente son los
 * del paso; el flujo de las velas nuevas se suma por su número. No calcula nada.
 */
export function withFlow(flow: FlowView | null, step: ReplayStep): FlowView | null {
  if (!step.flow) return flow
  const last = flow?.bars.at(-1)?.index ?? -1
  return {
    ...step.flow,
    bars: [...(flow?.bars ?? []), ...step.flow.bars.filter((b) => b.index > last)],
  }
}
