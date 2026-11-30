/**
 * El ingreso con contraseña y verificación en dos pasos (#960, ADR 0014 §1): las rutas
 * `/api/v1/auth/*` del gateway. Los tipos son los de `contracts/auth_*.v1`. La sesión va en una
 * cookie `HttpOnly` que pone el gateway: este código nunca la ve ni la guarda.
 *
 * La UI no decide nada: el gateway dice si hay cuenta, si la API pide sesión y si la sesión vale.
 */

/** `auth_status.v1`. */
export type AuthStatus = {
  enrolled: boolean
  required: boolean
  signed_in: boolean
  session_expires_at: string | null
  login_available: boolean
}

/** `auth_error.v1` `error`. */
export type AuthErrorCode =
  | 'no_session'
  | 'invalid'
  | 'locked'
  | 'rate_limited'
  | 'not_enrolled'
  | 'already_enrolled'
  | 'invalid_enroll_code'
  | 'bad_input'
  | 'unavailable'

/** Un rechazo del gateway, con el texto para mostrar (`auth_error.v1`). */
export class AuthError extends Error {
  readonly code: AuthErrorCode | 'network'
  readonly lockedUntil?: string

  constructor(code: AuthErrorCode | 'network', message: string, lockedUntil?: string) {
    super(message)
    this.code = code
    this.lockedUntil = lockedUntil
  }
}

/** `auth_login.v1` `$defs/reply`. */
export type SessionReply = { signed_in: boolean; session_expires_at: string | null }

/** `auth_enroll.v1` `$defs/start_reply`. */
export type EnrollStart = { otpauth_uri: string; secret: string; issuer: string; account: string }

/** `auth_enroll.v1` `$defs/finish_reply`. */
export type EnrollDone = { recovery_codes: string[]; session_expires_at: string }

const BASE = '/api/v1/auth'

async function call<T>(path: string, body?: unknown): Promise<T> {
  let res: Response
  try {
    res = await fetch(`${BASE}/${path}`, {
      method: body === undefined ? 'GET' : 'POST',
      credentials: 'same-origin',
      headers:
        body === undefined
          ? { Accept: 'application/json' }
          : { Accept: 'application/json', 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch {
    throw new AuthError('network', 'No se pudo conectar con el motor. Probá de nuevo.')
  }
  const text = await res.text()
  let json: unknown = null
  try {
    json = text ? JSON.parse(text) : null
  } catch {
    // un rechazo en texto (403 sin token anti-CSRF, 413…)
  }
  if (!res.ok) {
    const e = json as { error?: AuthErrorCode; message?: string; locked_until?: string } | null
    if (e?.error && e.message) throw new AuthError(e.error, e.message, e.locked_until)
    throw new AuthError(
      'unavailable',
      res.status === 403
        ? 'El motor rechazó el pedido (falta el token local CFDS_GATEWAY_TOKEN).'
        : `El motor respondió ${res.status}.`,
    )
  }
  return json as T
}

/** `GET /api/v1/auth/status`. */
export const fetchAuthStatus = () => call<AuthStatus>('status')

/** `POST /api/v1/auth/login`: con el código de la app o con un código de recuperación. */
export const login = (
  req: { email: string; password: string } & ({ code: string } | { recovery_code: string }),
) => call<SessionReply>('login', req)

/** `POST /api/v1/auth/enroll/start`. */
export const enrollStart = (code: string) => call<EnrollStart>('enroll/start', { code })

/** `POST /api/v1/auth/enroll/finish`. */
export const enrollFinish = (req: {
  code: string
  email: string
  password: string
  totp: string
}) => call<EnrollDone>('enroll/finish', req)

/** `POST /api/v1/auth/logout`: solo este navegador. */
export const logout = () => call<SessionReply>('logout', {})

/** `POST /api/v1/auth/logout_all`: todas las sesiones. */
export const logoutAll = () => call<SessionReply>('logout_all', {})

/** El evento que avisa que la API pidió sesión (un 401 de una ruta protegida). */
export const AUTH_REQUIRED_EVENT = 'cfds:auth-required'

let installed = false

/**
 * Mira las respuestas de `fetch`: si una ruta protegida de `/api` responde 401, avisa con
 * {@link AUTH_REQUIRED_EVENT} (la app vuelve a la pantalla de ingreso). Se instala una vez; no
 * cambia la respuesta.
 */
export function installAuthWatch() {
  if (installed || typeof window === 'undefined' || typeof window.fetch !== 'function') return
  installed = true
  const original = window.fetch.bind(window)
  window.fetch = async (input, init) => {
    const res = await original(input, init)
    if (res.status === 401) {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
      const path = new URL(url, window.location.href).pathname
      if (path.startsWith('/api/') && !path.startsWith(`${BASE}/`)) {
        window.dispatchEvent(new Event(AUTH_REQUIRED_EVENT))
      }
    }
    return res
  }
}
