/**
 * Ajustes → Sesión (#960): cerrar la sesión de este navegador o todas, y el estado del ingreso.
 * Mientras no se hizo el alta, avisa y lleva a la pantalla de alta.
 */
import { LogOut } from 'lucide-react'
import { useState } from 'react'

import { AuthError, logout, logoutAll, type AuthStatus } from '@/lib/auth-api'

const action =
  'flex min-h-8 items-center gap-2 text-[12px] font-semibold text-foreground underline-offset-4 hover:underline disabled:opacity-60'

/** `2026-12-07T12:00:00Z` → `07/12 12:00 UTC`. */
function untilText(iso: string) {
  const d = new Date(iso)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${p(d.getUTCDate())}/${p(d.getUTCMonth() + 1)} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())} UTC`
}

export function SessionSettings({
  status,
  onSignedOut,
  onEnroll,
}: {
  status: AuthStatus | null
  /** después de cerrar la sesión: volver a la pantalla de ingreso */
  onSignedOut: () => void
  /** abrir el alta (solo si todavía no hay cuenta) */
  onEnroll: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [confirmAll, setConfirmAll] = useState(false)
  const [error, setError] = useState('')

  if (!status) return <p className="text-[12px] text-muted-foreground">Sin datos del ingreso.</p>

  if (!status.enrolled) {
    return (
      <div className="grid gap-1">
        <p className="text-[12px] text-muted-foreground">
          {status.required
            ? 'No hay cuenta activa: hacé el alta con un código del Mac mini.'
            : 'El ingreso con contraseña y 2FA todavía no está activado: la app está abierta dentro de la tailnet.'}
        </p>
        <button type="button" className={action} onClick={onEnroll}>
          Dar de alta con un código
        </button>
      </div>
    )
  }

  const run = async (f: () => Promise<unknown>) => {
    setBusy(true)
    setError('')
    try {
      await f()
      onSignedOut()
    } catch (e) {
      setError(e instanceof AuthError ? e.message : 'No se pudo cerrar la sesión.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="grid gap-1">
      {status.session_expires_at && (
        <p className="text-[12px] text-muted-foreground">
          Sesión activa hasta el {untilText(status.session_expires_at)}.
        </p>
      )}
      <button type="button" className={action} disabled={busy} onClick={() => void run(logout)}>
        <LogOut className="size-4" aria-hidden="true" />
        Cerrar sesión
      </button>
      {confirmAll ? (
        <div className="grid gap-1 rounded-sm border border-border p-2">
          <p className="text-[12px]">
            Se cierran todas las sesiones, también la de este navegador y las de los celulares.
          </p>
          <div className="flex gap-4">
            <button
              type="button"
              className={action}
              disabled={busy}
              onClick={() => void run(logoutAll)}
            >
              Sí, cerrar todas
            </button>
            <button type="button" className={action} onClick={() => setConfirmAll(false)}>
              Cancelar
            </button>
          </div>
        </div>
      ) : (
        <button type="button" className={action} onClick={() => setConfirmAll(true)}>
          Cerrar todas las sesiones
        </button>
      )}
      {error && (
        <p role="alert" className="text-[12px] text-down">
          {error}
        </p>
      )}
    </div>
  )
}
