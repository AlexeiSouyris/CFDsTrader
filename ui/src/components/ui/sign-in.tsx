/**
 * Ingreso y alta (#960, ADR 0014 §1). Aspecto de "modern-login-signup" (21st.dev, #958): fondo
 * negro con matriz de puntos animada (`dot-matrix.tsx`, WebGL2 sin three.js), viñeta radial y
 * tarjeta oscura al centro; siempre oscuro, sin botones sociales ni pie de términos.
 *
 * - **Ingreso:** email, contraseña y el código de 6 dígitos de la app de autenticación (TOTP), o
 *   uno de los códigos de recuperación de un solo uso.
 * - **Alta:** el código de un solo uso que imprime `auth_enroll` en el Mac mini; después el QR
 *   del TOTP (dibujado en el navegador), email, contraseña y el primer código; al final, los
 *   códigos de recuperación, que se muestran una sola vez.
 *
 * Todo lo decide el gateway (`/api/v1/auth/*`): esta pantalla valida solo el formato. La sesión va
 * en una cookie `HttpOnly` que pone el gateway.
 */
import { useId, useState, type FormEvent, type ReactNode } from 'react'

import { CandlestickIcon } from '@/components/ui/animated-icons'
import { DotMatrix } from '@/components/ui/dot-matrix'
import { TotpQr } from '@/components/ui/totp-qr'
import { AuthError, enrollFinish, enrollStart, login, type EnrollStart } from '@/lib/auth-api'

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/
/** `config/auth.toml` `[password] min_chars` (el gateway lo vuelve a verificar). */
const MIN_PASSWORD = 12

const field =
  'w-full rounded-[6px] border border-[#333] bg-black px-3 py-2.5 text-[14px] font-normal text-[#ededed] placeholder:text-muted-foreground focus:border-[#555] focus:outline-2 focus:outline-ring'
// etiquetas visibles (#579): el texto de ejemplo desaparece al escribir y no alcanza como nombre
const labelCls = 'grid gap-1.5 text-[12px] font-semibold'
const primary =
  'mt-6 w-full rounded-[6px] bg-[#ededed] py-2.5 text-[14px] font-semibold text-black hover:bg-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:opacity-60'
const link =
  'text-[12px] font-semibold text-[#ededed] underline-offset-4 hover:underline focus-visible:outline-2 focus-visible:outline-ring'

function message(e: unknown): string {
  if (e instanceof AuthError) return e.message
  return 'Algo salió mal. Probá de nuevo.'
}

/** La tarjeta sobre el fondo de puntos. */
function Frame({
  title,
  subtitle,
  onSubmit,
  error,
  children,
}: {
  title: string
  subtitle: string
  onSubmit: (e: FormEvent) => void
  error: string
  children: ReactNode
}) {
  const errorId = useId()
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
        onSubmit={onSubmit}
        noValidate
        aria-describedby={error ? errorId : undefined}
        className="w-full max-w-[400px] rounded-[12px] border border-[#222] bg-[#121212] p-8 shadow-[0_20px_60px_-10px_rgb(0_0_0/0.8),0_0_0_1px_rgb(255_255_255/0.02)]"
      >
        <span className="mx-auto mb-5 grid size-12 place-items-center rounded-full border border-[#333] bg-black text-[#ededed]">
          <CandlestickIcon size={24} playOnMount duration={1.6} />
        </span>
        <h1 className="text-center text-2xl font-semibold tracking-tight">{title}</h1>
        <p className="mt-1.5 mb-6 text-center text-[13px] text-muted-foreground">{subtitle}</p>
        {children}
        {error && (
          <p id={errorId} role="alert" className="mt-3 text-[12px] text-down">
            {error}
          </p>
        )}
      </form>
    </div>
  )
}

type Mode = 'login' | 'recovery' | 'enroll'

export function SignIn({
  onSignIn,
  enrolled = true,
  loginAvailable = true,
}: {
  onSignIn: () => void
  /** `auth_status.v1` `enrolled`: sin cuenta, abre en el alta */
  enrolled?: boolean
  /** `auth_status.v1` `login_available` */
  loginAvailable?: boolean
}) {
  const [mode, setMode] = useState<Mode>(enrolled ? 'login' : 'enroll')
  if (mode === 'enroll') return <Enroll onDone={onSignIn} onLogin={() => setMode('login')} />
  return (
    <Login
      recovery={mode === 'recovery'}
      loginAvailable={loginAvailable}
      onSignIn={onSignIn}
      onMode={setMode}
    />
  )
}

function Login({
  recovery,
  loginAvailable,
  onSignIn,
  onMode,
}: {
  recovery: boolean
  loginAvailable: boolean
  onSignIn: () => void
  onMode: (m: Mode) => void
}) {
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [code, setCode] = useState('')
  const [error, setError] = useState(
    loginAvailable ? '' : 'El ingreso todavía no está configurado en el motor (falta la clave).',
  )
  const [busy, setBusy] = useState(false)
  const codeHint = useId()

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (busy) return
    if (!email || !password || !code)
      return setError(
        recovery
          ? 'Completá el email, la contraseña y el código de recuperación.'
          : 'Completá el email, la contraseña y el código.',
      )
    if (!EMAIL.test(email)) return setError('El email no tiene un formato válido.')
    if (!recovery && !/^\d{6}$/.test(code))
      return setError('El código del segundo factor tiene 6 dígitos.')
    if (recovery && !/^[A-Za-z2-7 -]{16,40}$/.test(code))
      return setError('El código de recuperación tiene 16 letras y números (con o sin guiones).')
    setError('')
    setBusy(true)
    try {
      await login(recovery ? { email, password, recovery_code: code } : { email, password, code })
      onSignIn()
    } catch (err) {
      setError(message(err))
      setCode('')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Frame
      title="Ingresar a CFDsTrader"
      subtitle="Fondo del grupo · modo simulación"
      onSubmit={submit}
      error={error}
    >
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
        {recovery ? (
          <label className={labelCls}>
            Código de recuperación
            <input
              className={`${field} font-mono uppercase`}
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              maxLength={40}
              placeholder="XXXX-XXXX-XXXX-XXXX"
              aria-describedby={codeHint}
              value={code}
              onChange={(e) => setCode(e.target.value)}
            />
          </label>
        ) : (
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
        )}
        <span id={codeHint} className="-mt-1.5 text-[11px] text-muted-foreground">
          {recovery
            ? 'Uno de los 10 que guardaste en el alta. Cada uno sirve una sola vez.'
            : 'El de tu app de autenticación (2FA).'}
        </span>
      </div>
      <button type="submit" disabled={busy} className={primary}>
        {busy ? 'Verificando…' : 'Entrar'}
      </button>
      <div className="mt-4 grid justify-items-center gap-2">
        <button
          type="button"
          className={link}
          onClick={() => {
            setCode('')
            setError('')
            onMode(recovery ? 'login' : 'recovery')
          }}
        >
          {recovery ? 'Usar el código de la app' : 'Usar un código de recuperación'}
        </button>
      </div>
      <hr className="my-5 border-0 border-t border-[#222]" />
      <p className="text-center text-[11px] text-muted-foreground">
        ¿Primera vez o después de un reseteo?{' '}
        <button type="button" className={link} onClick={() => onMode('enroll')}>
          Dar de alta con un código
        </button>
      </p>
    </Frame>
  )
}

type EnrollStep =
  | { step: 'code' }
  | { step: 'setup'; code: string; start: EnrollStart }
  | { step: 'codes'; codes: string[] }

function Enroll({ onDone, onLogin }: { onDone: () => void; onLogin: () => void }) {
  const [state, setState] = useState<EnrollStep>({ step: 'code' })
  const [code, setCode] = useState('')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [repeat, setRepeat] = useState('')
  const [totp, setTotp] = useState('')
  const [saved, setSaved] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const secretId = useId()

  const run = async (f: () => Promise<void>) => {
    if (busy) return
    setBusy(true)
    try {
      await f()
    } catch (err) {
      setError(message(err))
    } finally {
      setBusy(false)
    }
  }

  if (state.step === 'code') {
    const submit = (e: FormEvent) => {
      e.preventDefault()
      if (!code.trim()) return setError('Escribí el código de alta.')
      setError('')
      void run(async () => {
        const start = await enrollStart(code.trim())
        setState({ step: 'setup', code: code.trim(), start })
      })
    }
    return (
      <Frame
        title="Dar de alta la cuenta"
        subtitle="Paso 1 de 3 · el código del Mac mini"
        onSubmit={submit}
        error={error}
      >
        <p className="text-[12px] leading-relaxed text-muted-foreground">
          En el Mac mini corré <code className="font-mono">sh infra/scripts/auth.sh enroll</code>.
          Imprime un código de un solo uso que vence a los 30 minutos.
        </p>
        <label className={`${labelCls} mt-4`}>
          Código de alta
          <input
            className={`${field} font-mono uppercase`}
            autoComplete="off"
            autoCapitalize="characters"
            spellCheck={false}
            maxLength={64}
            placeholder="XXXX-XXXX-XXXX-XXXX-XXXX"
            value={code}
            onChange={(e) => setCode(e.target.value)}
          />
        </label>
        <button type="submit" disabled={busy} className={primary}>
          {busy ? 'Verificando…' : 'Seguir'}
        </button>
        <p className="mt-4 text-center">
          <button type="button" className={link} onClick={onLogin}>
            Ya tengo cuenta: ingresar
          </button>
        </p>
      </Frame>
    )
  }

  if (state.step === 'setup') {
    const submit = (e: FormEvent) => {
      e.preventDefault()
      if (!EMAIL.test(email)) return setError('El email no tiene un formato válido.')
      if ([...password].length < MIN_PASSWORD)
        return setError(`La contraseña tiene que tener al menos ${MIN_PASSWORD} caracteres.`)
      if (password !== repeat) return setError('Las dos contraseñas no coinciden.')
      if (!/^\d{6}$/.test(totp)) return setError('El código de la app tiene 6 dígitos.')
      setError('')
      void run(async () => {
        const done = await enrollFinish({ code: state.code, email, password, totp })
        setPassword('')
        setRepeat('')
        setState({ step: 'codes', codes: done.recovery_codes })
      }).finally(() => setTotp(''))
    }
    return (
      <Frame
        title="Verificación en dos pasos"
        subtitle="Paso 2 de 3 · escaneá el QR y elegí la contraseña"
        onSubmit={submit}
        error={error}
      >
        <TotpQr
          uri={state.start.otpauth_uri}
          label={`Código QR para la app de autenticación (${state.start.issuer})`}
        />
        <p className="mt-3 text-center text-[11px] text-muted-foreground">
          Escanealo con Google Authenticator, Microsoft Authenticator, 1Password, Bitwarden u otra
          app de códigos (TOTP).
        </p>
        <details className="mt-2 text-[11px] text-muted-foreground">
          <summary className="cursor-pointer text-center">
            ¿No podés escanear? Ver el secreto
          </summary>
          <p id={secretId} className="mt-2 font-mono text-[12px] break-all text-[#ededed]">
            {state.start.secret.replace(/(.{4})/g, '$1 ').trim()}
          </p>
        </details>
        <div className="mt-4 grid gap-3">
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
            Contraseña nueva
            <input
              className={field}
              type="password"
              autoComplete="new-password"
              placeholder={`${MIN_PASSWORD} caracteres o más`}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          <label className={labelCls}>
            Repetir la contraseña
            <input
              className={field}
              type="password"
              autoComplete="new-password"
              value={repeat}
              onChange={(e) => setRepeat(e.target.value)}
            />
          </label>
          <label className={labelCls}>
            Código de la app
            <input
              className={`${field} tracking-[0.4em] placeholder:tracking-normal`}
              inputMode="numeric"
              autoComplete="one-time-code"
              maxLength={6}
              placeholder="6 dígitos"
              value={totp}
              onChange={(e) => setTotp(e.target.value.replace(/\D/g, ''))}
            />
          </label>
        </div>
        <button type="submit" disabled={busy} className={primary}>
          {busy ? 'Creando la cuenta…' : 'Crear la cuenta'}
        </button>
      </Frame>
    )
  }

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!saved) return setError('Marcá que guardaste los códigos para seguir.')
    onDone()
  }
  return (
    <Frame
      title="Códigos de recuperación"
      subtitle="Paso 3 de 3 · se muestran una sola vez"
      onSubmit={submit}
      error={error}
    >
      <p className="text-[12px] leading-relaxed text-muted-foreground">
        Si perdés el celular, cada uno de estos códigos te deja entrar una vez. Guardalos en tu
        gestor de contraseñas o impresos en un lugar seguro: no se pueden volver a ver.
      </p>
      <ol
        aria-label="Códigos de recuperación"
        className="mt-4 grid grid-cols-2 gap-x-4 gap-y-1.5 rounded-[6px] border border-[#333] bg-black p-3 font-mono text-[13px]"
      >
        {state.codes.map((c) => (
          <li key={c}>{c}</li>
        ))}
      </ol>
      <button
        type="button"
        className={`${link} mt-3`}
        onClick={() => {
          void navigator.clipboard?.writeText(state.codes.join('\n')).catch(() => {
            // sin portapapeles: se copian a mano
          })
        }}
      >
        Copiar los códigos
      </button>
      <label className="mt-4 flex items-start gap-2 text-[12px]">
        <input
          type="checkbox"
          checked={saved}
          onChange={(e) => setSaved(e.target.checked)}
          className="mt-0.5"
        />
        Ya los guardé en un lugar seguro.
      </label>
      <button type="submit" className={primary}>
        Entrar a la app
      </button>
    </Frame>
  )
}
