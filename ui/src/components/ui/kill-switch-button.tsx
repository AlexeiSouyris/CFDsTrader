/**
 * Kill switch manual (#869): un botón rojo que **primero avisa** y solo activa si el dueño
 * confirma. Cancelar (o Escape) no manda nada. Solo activa: desactivar no existe desde la
 * terminal (spec §1.2). El estado lo decide el motor; la UI solo pide y muestra la respuesta.
 */
import { OctagonAlert } from 'lucide-react'
import { useEffect, useId, useRef, useState } from 'react'

import { activateKillSwitch } from '@/lib/paper-api'

const DEFAULT_REASON = 'Activado a mano desde la terminal'

export function KillSwitchButton({ onActivated }: { onActivated?: () => void }) {
  const [open, setOpen] = useState(false)
  const [reason, setReason] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const cancelRef = useRef<HTMLButtonElement>(null)
  const titleId = useId()
  const descId = useId()

  useEffect(() => {
    if (!open) return
    cancelRef.current?.focus()
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !sending) setOpen(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, sending])

  const close = () => {
    setOpen(false)
    setError(null)
    setReason('')
  }

  const confirm = async () => {
    setSending(true)
    setError(null)
    try {
      await activateKillSwitch(reason.trim() || DEFAULT_REASON)
      close()
      onActivated?.()
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setSending(false)
    }
  }

  return (
    <>
      <button
        type="button"
        data-kill-switch-button
        onClick={() => setOpen(true)}
        className="inline-flex min-h-8 items-center gap-1.5 rounded-full border border-down bg-down/10 px-3 py-1 text-[11.5px] font-bold whitespace-nowrap text-down hover:bg-down hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-down"
      >
        <OctagonAlert className="size-3.5" aria-hidden="true" />
        Activar kill switch
      </button>
      {open && (
        <div className="fixed inset-0 z-50 grid place-items-center bg-black/60 p-4">
          <div
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={titleId}
            aria-describedby={descId}
            className="panel grid w-full max-w-md gap-3 rounded-section border-2 border-down p-5"
          >
            <h2
              id={titleId}
              className="flex items-center gap-2 text-[16px] font-extrabold text-down"
            >
              <OctagonAlert className="size-5 shrink-0" aria-hidden="true" />
              ¿Activar el kill switch?
            </h2>
            <div id={descId} className="grid gap-2 text-[13px]">
              <p>
                <strong>Atención:</strong> el broker simulado deja de aceptar órdenes nuevas,
                también las del runner automático.
              </p>
              <p>
                <strong>No se puede deshacer desde la terminal.</strong> Volver a operar es una
                decisión aparte del dueño.
              </p>
            </div>
            <label className="grid gap-1 text-[12px] font-semibold">
              Motivo (opcional)
              <input
                type="text"
                value={reason}
                maxLength={200}
                onChange={(e) => setReason(e.target.value)}
                placeholder={DEFAULT_REASON}
                className="rounded-md border border-border bg-transparent px-2 py-1.5 text-[13px] font-normal"
              />
            </label>
            {error && (
              <p role="alert" className="text-[12px] font-semibold text-down">
                No se pudo activar: {error}
              </p>
            )}
            <div className="flex flex-wrap justify-end gap-2">
              <button
                ref={cancelRef}
                type="button"
                onClick={close}
                disabled={sending}
                className="min-h-9 rounded-full border border-border px-4 text-[13px] font-bold"
              >
                Cancelar
              </button>
              <button
                type="button"
                onClick={confirm}
                disabled={sending}
                className="min-h-9 rounded-full bg-down px-4 text-[13px] font-bold text-white disabled:opacity-60"
              >
                {sending ? 'Activando…' : 'Sí, activar el kill switch'}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  )
}
