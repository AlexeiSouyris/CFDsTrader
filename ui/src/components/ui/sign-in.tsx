/**
 * Ingreso. Aspecto de "modern-login-signup" (21st.dev, #958): fondo negro con matriz de puntos
 * animada (`dot-matrix.tsx`, WebGL2 sin three.js), viñeta radial y tarjeta oscura al centro;
 * siempre oscuro, sin botones sociales, sin "crear cuenta" ni pie de términos.
 * Comportamiento de "Modern Stunning Sign In" (21st.dev), reescrito (#164):
 * - pide el código de 6 dígitos del segundo factor (spec §1.1: 2FA con TOTP);
 * - sin "Continuar con Google" ni imágenes de CDNs externos;
 * - es una maqueta: valida el formato y no envía nada a ningún lado.
 */
import { useId, useState, type FormEvent } from 'react'

import { CandlestickIcon } from '@/components/ui/animated-icons'
import { DotMatrix } from '@/components/ui/dot-matrix'

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

export function SignIn({ onSignIn }: { onSignIn: () => void }) {
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const errorId = useId()
  const codeHint = useId()

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!email || !password || !code)
      return setError('Completá el email, la contraseña y el código.')
    if (!EMAIL.test(email)) return setError('El email no tiene un formato válido.')
    if (!/^\d{6}$/.test(code)) return setError('El código del segundo factor tiene 6 dígitos.')
    setError('')
    onSignIn()
  }

  const field =
    'w-full rounded-[6px] border border-[#333] bg-black px-3 py-2.5 text-[14px] font-normal text-[#ededed] placeholder:text-muted-foreground focus:border-[#555] focus:outline-2 focus:outline-ring'

  // etiquetas visibles (#579): el texto de ejemplo desaparece al escribir y no alcanza como nombre
  const labelCls = 'grid gap-1.5 text-[12px] font-semibold'

  return (
    <div
      data-theme="dark"
      className="relative isolate grid min-h-svh place-items-center overflow-hidden bg-black px-4 py-10 text-[#ededed]"
    >
      <DotMatrix className="absolute inset-0 -z-10 size-full" />
      {/* viñeta: oscurece el centro y los bordes para que la tarjeta se lea sobre los puntos */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(ellipse_at_center,rgb(0_0_0/0.9)_0%,rgb(0_0_0/0.45)_30%,transparent_65%)]"
      />
      <form
        onSubmit={submit}
        noValidate
        aria-describedby={error ? errorId : undefined}
        className="w-full max-w-[400px] rounded-[12px] border border-[#222] bg-[#121212] p-8 shadow-[0_20px_60px_-10px_rgb(0_0_0/0.8),0_0_0_1px_rgb(255_255_255/0.02)]"
      >
        <span className="mx-auto mb-5 grid size-12 place-items-center rounded-full border border-[#333] bg-black text-[#ededed]">
          <CandlestickIcon size={24} playOnMount duration={1.6} />
        </span>
        <h1 className="text-center text-2xl font-semibold tracking-tight">Ingresar a CFDsTrader</h1>
        <p className="mt-1.5 mb-6 text-center text-[13px] text-muted-foreground">
          Fondo del grupo · modo simulación
        </p>
        <div className="grid gap-3">
          <label className={labelCls}>
            Email
            <input
              className={field}
              type="email"
              autoComplete="username"
              placeholder="nombre@ejemplo.com"
              value={email}
              onChange={(e) => setEmail(e.target.value)}
            />
          </label>
          <label className={labelCls}>
            Contraseña
            <input
              className={field}
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          <label className={labelCls}>
            Código del segundo factor
            <input
              className={`${field} tracking-[0.4em] placeholder:tracking-normal`}
              inputMode="numeric"
              autoComplete="one-time-code"
              maxLength={6}
              placeholder="6 dígitos"
              aria-describedby={codeHint}
              value={code}
              onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))}
            />
          </label>
          <span id={codeHint} className="-mt-1.5 text-[11px] text-muted-foreground">
            El de tu app de autenticación (2FA).
          </span>
          {error && (
            <p id={errorId} role="alert" className="text-[12px] text-down">
              {error}
            </p>
          )}
        </div>
        <button
          type="submit"
          className="mt-6 w-full rounded-[6px] bg-[#ededed] py-2.5 text-[14px] font-semibold text-black hover:bg-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
        >
          Entrar
        </button>
        <hr className="my-5 border-0 border-t border-[#222]" />
        <p className="text-center text-[11px] text-muted-foreground">
          Maqueta: no se conecta a ningún servidor. Las cuentas las crea el responsable del fondo.
        </p>
      </form>
    </div>
  )
}
