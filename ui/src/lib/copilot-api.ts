/**
 * Copiloto local desde el gateway (#1125, épica #1031):
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/copilot/chat` | `copilot_request.v1` → líneas `copilot_event.v1` (NDJSON, streaming) |
 *
 * El modelo corre en la máquina (servicio Python, #1124) y solo lee rutas GET del gateway. Explica
 * los paneles con su fuente; no da consejos personales ni envía órdenes. La UI solo muestra.
 */

export interface CopilotRequest {
  question: string
  screen: { view: string; instrument?: string | null; timeframe?: string | null }
  history?: { role: 'user' | 'assistant'; text: string }[]
}

export type CopilotEvent =
  | { type: 'text'; text: string; sources: string[]; cited: boolean }
  | { type: 'tool'; name: string; path: string | null; ok: boolean }
  | { type: 'refused' | 'blocked'; text: string }
  | { type: 'error'; message: string }
  | { type: 'done'; sources: { name: string; path: string }[] }

/** Un turno de la conversación en la UI. */
export type Sentence = { text: string; sources: string[]; cited: boolean }
export type Turn =
  | { role: 'user'; text: string }
  | {
      role: 'assistant'
      sentences: Sentence[]
      reading: string[]
      notice: string | null
      error: string | null
      done: boolean
    }

export const EMPTY_ANSWER: Extract<Turn, { role: 'assistant' }> = {
  role: 'assistant',
  sentences: [],
  reading: [],
  notice: null,
  error: null,
  done: false,
}

/** Aplica un evento a la respuesta en curso. */
export function applyEvent(
  t: Extract<Turn, { role: 'assistant' }>,
  e: CopilotEvent,
): Extract<Turn, { role: 'assistant' }> {
  switch (e.type) {
    case 'text':
      return { ...t, sentences: [...t.sentences, e] }
    case 'tool':
      return e.ok ? { ...t, reading: [...t.reading, e.name] } : t
    case 'refused':
    case 'blocked':
      return { ...t, notice: e.text }
    case 'error':
      return { ...t, error: e.message, done: true }
    case 'done':
      return { ...t, done: true }
  }
}

/** Vista de la UI donde se ve lo que lee cada herramienta (para enlazar la fuente). */
export const SOURCE_VIEW: Record<string, { hash: string; label: string }> = {
  brief: { hash: 'brief', label: 'Brief diario' },
  noticias: { hash: 'noticias', label: 'Noticias' },
  calendario: { hash: 'noticias', label: 'Calendario' },
  pasos: { hash: 'energia', label: 'Pasos estrechos' },
  energia: { hash: 'energia', label: 'Energía' },
  gex: { hash: 'liquidez', label: 'GEX' },
  instrumentos: { hash: 'graficos', label: 'Instrumentos' },
  pantalla: { hash: '', label: 'Pantalla' },
}

/** Parte un texto en líneas completas y lo que queda sin terminar. */
export function splitLines(buffer: string): [string[], string] {
  const parts = buffer.split('\n')
  const rest = parts.pop() ?? ''
  return [parts.filter((l) => l.trim() !== ''), rest]
}

/**
 * Manda la pregunta y llama a `onEvent` con cada evento a medida que llega. Un estado HTTP de
 * error (por ejemplo 429 por el límite) se convierte en un evento `error`.
 */
export async function askCopilot(
  req: CopilotRequest,
  onEvent: (e: CopilotEvent) => void,
  signal?: AbortSignal,
): Promise<void> {
  const res = await fetch('/api/v1/copilot/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/x-ndjson' },
    body: JSON.stringify(req),
    signal,
  })
  if (!res.ok || !res.body) {
    const message =
      res.status === 429
        ? 'Demasiadas preguntas seguidas: esperá un minuto.'
        : res.status === 401
          ? 'La sesión venció: volvé a ingresar.'
          : `El gateway respondió ${res.status}.`
    onEvent({ type: 'error', message })
    return
  }
  const reader = res.body.getReader()
  const decoder = new TextDecoder()
  let buffer = ''
  for (;;) {
    const { done, value } = await reader.read()
    buffer += decoder.decode(value, { stream: !done })
    const [lines, rest] = splitLines(done ? `${buffer}\n` : buffer)
    buffer = rest
    for (const line of lines) {
      try {
        onEvent(JSON.parse(line) as CopilotEvent)
      } catch {
        onEvent({ type: 'error', message: 'Respuesta ilegible del copiloto.' })
      }
    }
    if (done) return
  }
}
