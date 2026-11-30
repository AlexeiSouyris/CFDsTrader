/**
 * Notas del Diario (#923, herramienta `tool.journal_notes` que abre la lección 3.4): después de un
 * ejercicio, tres líneas —¿seguí el plan?, ¿qué pasó?, ¿qué cambio?— sin juzgarse por el resultado.
 *
 * Se guardan en el motor (`POST /api/v1/journal/notes`, `journal_note.v1`), que pone la hora en UTC
 * y no las edita ni las borra. La UI solo arma el pedido y muestra lo guardado, de la más nueva a la
 * más vieja. El id de cada nota lo elige la UI al abrir el formulario: si el guardado se repite (un
 * doble clic, un reintento), el motor no la duplica.
 */
import { useId, useState, type FormEvent } from 'react'

import { dateUtc } from '@/lib/format'
import {
  NOTE_MAX_CHARS,
  saveNote,
  useNotes,
  type FollowedPlan,
  type JournalNote,
} from '@/lib/journal-api'
import { cn } from '@/lib/utils'

const PLAN: { value: FollowedPlan; label: string }[] = [
  { value: 'yes', label: 'Sí' },
  { value: 'partly', label: 'En parte' },
  { value: 'no', label: 'No' },
]

const PLAN_LABEL: Record<FollowedPlan, string> = {
  yes: 'Seguí el plan',
  partly: 'Seguí el plan en parte',
  no: 'No seguí el plan',
}

const TIME = new Intl.DateTimeFormat('es-ES', {
  hour: '2-digit',
  minute: '2-digit',
  timeZone: 'UTC',
})

/** Lo que el contrato no acepta y un textarea sí produce: espacios en los bordes, `\r` y tabs. */
const clean = (s: string) => s.replace(/\r\n?/g, '\n').replace(/\t/g, ' ').trim()

const field =
  'w-full rounded-sm border border-border bg-surface px-2.5 py-2 text-[13.5px] leading-relaxed'

function Note({ note }: { note: JournalNote }) {
  return (
    <li className="grid gap-1.5 border-t border-border pt-3 first:border-t-0 first:pt-0">
      <p className="flex flex-wrap items-baseline gap-x-3 text-[12px] text-muted-foreground">
        <time dateTime={note.written_at} className="font-mono">
          {dateUtc(note.written_at)} · {TIME.format(new Date(note.written_at))} UTC
        </time>
        <span
          className={cn(
            'font-semibold',
            note.followed_plan === 'yes' ? 'text-accent' : 'text-foreground',
          )}
        >
          {PLAN_LABEL[note.followed_plan]}
        </span>
      </p>
      <p className="max-w-[68ch] text-[13.5px] leading-relaxed whitespace-pre-line">
        <span className="font-semibold text-accent">Qué pasó · </span>
        {note.what_happened}
      </p>
      {note.what_to_change && (
        <p className="max-w-[68ch] text-[13.5px] leading-relaxed whitespace-pre-line">
          <span className="font-semibold text-accent">Qué cambio · </span>
          {note.what_to_change}
        </p>
      )}
    </li>
  )
}

export function JournalNotes() {
  const uid = useId()
  const [nonce, setNonce] = useState(0)
  const notes = useNotes(nonce)
  const [id, setId] = useState(() => crypto.randomUUID())
  const [plan, setPlan] = useState<FollowedPlan | null>(null)
  const [happened, setHappened] = useState('')
  const [change, setChange] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null)

  const ready = plan !== null && clean(happened) !== ''

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (plan === null || !ready || busy) return
    setBusy(true)
    setMessage(null)
    try {
      await saveNote({
        id,
        followed_plan: plan,
        what_happened: clean(happened),
        what_to_change: clean(change),
      })
      setId(crypto.randomUUID())
      setPlan(null)
      setHappened('')
      setChange('')
      setMessage({ ok: true, text: 'Nota guardada.' })
      setNonce((n) => n + 1)
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err)
      setMessage({ ok: false, text: `No se guardó la nota (${detail}). Probá de nuevo.` })
    } finally {
      setBusy(false)
    }
  }

  return (
    <section aria-labelledby={`${uid}-title`} className="grid max-w-[72ch] gap-5">
      <header className="grid gap-1">
        <h2 id={`${uid}-title`} className="font-serif text-[22px] leading-tight font-semibold">
          Notas
        </h2>
        <p className="text-[13px] text-muted-foreground">
          Después de cada ejercicio, tres líneas: si seguiste el plan, qué pasó y qué cambiarías.
          Sobre la decisión, no sobre el resultado. Una nota guardada no se edita.
        </p>
      </header>
      <form onSubmit={submit} className="panel-raised grid gap-4 rounded-section p-4">
        <fieldset className="grid gap-2">
          <legend className="mb-1 text-[13px] font-semibold">¿Seguiste el plan?</legend>
          <div className="flex flex-wrap gap-2">
            {PLAN.map((p) => (
              <label
                key={p.value}
                className={cn(
                  'flex min-h-11 cursor-pointer items-center gap-2 rounded-full border px-3.5 text-[13px] sm:min-h-9',
                  plan === p.value ? 'border-accent bg-surface font-semibold' : 'border-border',
                )}
              >
                <input
                  type="radio"
                  name={`${uid}-plan`}
                  value={p.value}
                  checked={plan === p.value}
                  onChange={() => setPlan(p.value)}
                  className="accent-accent"
                />
                {p.label}
              </label>
            ))}
          </div>
        </fieldset>
        <label className="grid gap-1.5 text-[13px] font-semibold">
          ¿Qué pasó?
          <textarea
            required
            rows={3}
            maxLength={NOTE_MAX_CHARS}
            value={happened}
            onChange={(e) => setHappened(e.target.value)}
            className={field}
          />
        </label>
        <label className="grid gap-1.5 text-[13px] font-semibold">
          <span>
            ¿Qué cambiarías la próxima vez?{' '}
            <span className="font-normal text-muted-foreground">(opcional)</span>
          </span>
          <textarea
            rows={2}
            maxLength={NOTE_MAX_CHARS}
            value={change}
            onChange={(e) => setChange(e.target.value)}
            className={field}
          />
        </label>
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            disabled={!ready || busy}
            className="panel flex min-h-11 items-center justify-center rounded-full px-4 py-2.5 text-[13px] font-bold disabled:cursor-not-allowed disabled:opacity-40"
          >
            {busy ? 'Guardando…' : 'Guardar nota'}
          </button>
          {message && (
            <p
              role={message.ok ? 'status' : 'alert'}
              className={cn('text-[12.5px]', message.ok ? 'text-muted-foreground' : 'text-down')}
            >
              {message.text}
            </p>
          )}
        </div>
      </form>
      {notes.status === 'loading' ? (
        <p role="status" className="text-[13px] text-muted-foreground">
          Pidiendo las notas al motor…
        </p>
      ) : notes.status === 'error' ? (
        <p role="alert" className="text-[13px] text-muted-foreground">
          {`No se pudieron leer las notas (${notes.message}).`}
        </p>
      ) : notes.data.notes.length === 0 ? (
        <p role="status" className="text-[13px] text-muted-foreground">
          Todavía no escribiste ninguna nota.
        </p>
      ) : (
        <>
          <ol aria-label="Notas guardadas" className="grid gap-3">
            {notes.data.notes.map((n) => (
              <Note key={n.id} note={n} />
            ))}
          </ol>
          {notes.data.notes.length === notes.data.limit && (
            <p className="text-[12px] text-muted-foreground">
              Se muestran las últimas {notes.data.limit} notas.
            </p>
          )}
        </>
      )}
    </section>
  )
}
