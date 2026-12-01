/**
 * Panel del copiloto local (#1125): preguntás sobre lo que tenés en pantalla y el modelo local
 * responde leyendo los paneles del motor. Cada oración muestra su fuente; la que no tiene una
 * fuente válida (o trae un número que no está en lo que leyó) se marca «sin verificar». No da
 * consejos personales ni envía órdenes: eso lo rechaza el servicio antes de llamar al modelo.
 */
import { Bot, Send, Square, X } from 'lucide-react'
import { useRef, useState } from 'react'

import {
  EMPTY_ANSWER,
  SOURCE_VIEW,
  applyEvent,
  askCopilot,
  type CopilotEvent,
  type Turn,
} from '@/lib/copilot-api'
import { cn } from '@/lib/utils'

const plain = (t: Turn) =>
  t.role === 'user' ? t.text : (t.notice ?? t.sentences.map((s) => s.text).join(' '))

function SourceLink({ name }: { name: string }) {
  const v = SOURCE_VIEW[name]
  if (!v || !v.hash) return <span className="text-muted-foreground">{v?.label ?? name}</span>
  return (
    <a href={`#${v.hash}`} className="underline underline-offset-2">
      {v.label}
    </a>
  )
}

export function CopilotPanel({ view }: { view: string }) {
  const [open, setOpen] = useState(false)
  const [turns, setTurns] = useState<Turn[]>([])
  const [question, setQuestion] = useState('')
  const [busy, setBusy] = useState(false)
  const ctrl = useRef<AbortController | null>(null)

  const send = async () => {
    const q = question.trim()
    if (!q || busy) return
    const history = turns
      .filter((t) => t.role === 'user' || t.done)
      .map((t) => ({ role: t.role, text: plain(t) }))
    setTurns((ts) => [...ts, { role: 'user', text: q }, EMPTY_ANSWER])
    setQuestion('')
    setBusy(true)
    ctrl.current = new AbortController()
    const update = (e: CopilotEvent) =>
      setTurns((ts) => {
        const last = ts[ts.length - 1]
        return last?.role === 'assistant' ? [...ts.slice(0, -1), applyEvent(last, e)] : ts
      })
    try {
      await askCopilot(
        {
          question: q,
          screen: { view: /^[a-z0-9_-]{1,40}$/.test(view) ? view : 'inicio' },
          history,
        },
        update,
        ctrl.current.signal,
      )
    } catch (e) {
      if (!(e instanceof DOMException && e.name === 'AbortError'))
        update({ type: 'error', message: 'El gateway no respondió.' })
    } finally {
      update({ type: 'done', sources: [] })
      setBusy(false)
    }
  }

  if (!open)
    return (
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="panel fixed right-3 bottom-20 z-40 inline-flex min-h-10 items-center gap-1.5 rounded-full px-3 text-[12.5px] font-semibold shadow-lg sm:bottom-4"
      >
        <Bot aria-hidden className="size-4" />
        Copiloto
      </button>
    )

  return (
    <section
      aria-label="Copiloto local"
      className="panel fixed right-3 bottom-20 z-40 grid max-h-[70vh] w-[min(26rem,calc(100vw-1.5rem))] grid-rows-[auto_1fr_auto] rounded-section shadow-xl sm:bottom-4"
    >
      <header className="flex items-start justify-between gap-2 border-b border-border px-3 py-2">
        <div className="grid">
          <h2 className="text-[13px] font-bold">Copiloto local</h2>
          <p className="text-[11px] text-muted-foreground">
            Explica lo que muestran los paneles, con su fuente. No da consejos ni envía órdenes.
          </p>
        </div>
        <button
          type="button"
          aria-label="Cerrar el copiloto"
          onClick={() => {
            ctrl.current?.abort()
            setOpen(false)
          }}
          className="rounded p-1 hover:bg-muted"
        >
          <X aria-hidden className="size-4" />
        </button>
      </header>
      <ol
        className="grid content-start gap-2 overflow-y-auto px-3 py-2 text-[12.5px]"
        aria-live="polite"
      >
        {turns.length === 0 && (
          <li className="text-muted-foreground">
            Por ejemplo: «¿Qué dice el brief de hoy?» o «¿Cómo están los pasos estrechos?».
          </li>
        )}
        {turns.map((t, i) =>
          t.role === 'user' ? (
            <li key={i} className="justify-self-end rounded bg-muted px-2 py-1">
              {t.text}
            </li>
          ) : (
            <li key={i} className="grid gap-1" data-copilot-answer>
              {t.reading.length > 0 && (
                <p className="text-[11px] text-muted-foreground">
                  Leyó: {[...new Set(t.reading)].map((n) => SOURCE_VIEW[n]?.label ?? n).join(', ')}
                </p>
              )}
              {t.notice && (
                <p role="note" className="rounded border border-border px-2 py-1">
                  {t.notice}
                </p>
              )}
              {t.sentences.length > 0 && (
                <p>
                  {t.sentences.map((s, j) => (
                    <span
                      key={j}
                      data-cited={s.cited}
                      className={cn(!s.cited && 'text-muted-foreground')}
                    >
                      {s.text}
                      {!s.cited && <span className="text-[10.5px]"> (sin verificar)</span>}{' '}
                    </span>
                  ))}
                </p>
              )}
              {t.done && t.sentences.length > 0 && (
                <p className="text-[11px] text-muted-foreground">
                  Fuentes:{' '}
                  {[...new Set(t.sentences.flatMap((s) => s.sources))].map((n, k) => (
                    <span key={n}>
                      {k > 0 && ' · '}
                      <SourceLink name={n} />
                    </span>
                  ))}
                </p>
              )}
              {t.error && (
                <p role="alert" className="text-[12px]">
                  {t.error}
                </p>
              )}
              {!t.done && !t.sentences.length && !t.notice && (
                <p role="status" className="text-muted-foreground">
                  Pensando con el modelo local…
                </p>
              )}
            </li>
          ),
        )}
      </ol>
      <form
        className="flex items-end gap-2 border-t border-border px-3 py-2"
        onSubmit={(e) => {
          e.preventDefault()
          void send()
        }}
      >
        <label className="grid flex-1">
          <span className="sr-only">Pregunta</span>
          <textarea
            value={question}
            maxLength={1000}
            rows={2}
            onChange={(e) => setQuestion(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault()
                void send()
              }
            }}
            placeholder="Preguntá sobre lo que ves…"
            className="min-h-10 resize-none rounded border border-border bg-transparent px-2 py-1"
          />
        </label>
        {busy ? (
          <button
            type="button"
            aria-label="Cortar la respuesta"
            onClick={() => ctrl.current?.abort()}
            className="rounded border border-border p-2"
          >
            <Square aria-hidden className="size-4" />
          </button>
        ) : (
          <button
            type="submit"
            aria-label="Preguntar"
            disabled={!question.trim()}
            className="rounded border border-border p-2 disabled:opacity-50"
          >
            <Send aria-hidden className="size-4" />
          </button>
        )}
      </form>
    </section>
  )
}
