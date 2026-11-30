/**
 * Ingreso real (#960, ADR 0014 §1): la pantalla de ingreso con código de la app o de
 * recuperación, el alta en tres pasos con el QR dibujado en el navegador, Ajustes → Sesión y el
 * aviso de 401. El gateway se simula con `fetch`.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import App from '@/App'
import { SessionSettings } from '@/components/ui/session-settings'
import { SignIn } from '@/components/ui/sign-in'
import { AUTH_REQUIRED_EVENT, installAuthWatch, type AuthStatus } from '@/lib/auth-api'

afterEach(() => {
  vi.restoreAllMocks()
})

type Handler = (path: string, body: unknown) => { status?: number; json: unknown }

/** `fetch` simulado: cada pedido pasa por `handler` y queda anotado. */
function gateway(handler: Handler) {
  const calls: { path: string; body: unknown }[] = []
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
    const path = String(input)
    // las vistas piden sus datos: sin gateway, 404 (no son parte de esta prueba)
    if (!path.startsWith('/api/v1/auth/')) return new Response('', { status: 404 })
    const body = init?.body ? JSON.parse(String(init.body)) : undefined
    calls.push({ path, body })
    const r = handler(path, body)
    return new Response(JSON.stringify(r.json), { status: r.status ?? 200 })
  })
  return calls
}

const STATUS: AuthStatus = {
  enrolled: true,
  required: true,
  signed_in: false,
  session_expires_at: null,
  login_available: true,
}

const type = (label: string | RegExp, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } })

describe('ingreso', () => {
  it('muestra el error del motor y no entra', async () => {
    gateway(() => ({
      status: 401,
      json: { error: 'invalid', message: 'Email, contraseña o código incorrectos.' },
    }))
    const onSignIn = vi.fn()
    render(<SignIn onSignIn={onSignIn} />)
    type('Email', 'yo@ejemplo.com')
    type('Contraseña', 'una contraseña larga')
    type('Código del segundo factor', '123456')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Entrar' })))
    expect(screen.getByRole('alert')).toHaveTextContent('Email, contraseña o código incorrectos.')
    expect(onSignIn).not.toHaveBeenCalled()
    // el código se borra para escribir el siguiente
    expect(screen.getByLabelText('Código del segundo factor')).toHaveValue('')
  })

  it('con la cuenta bloqueada dice hasta cuándo', async () => {
    gateway(() => ({
      status: 423,
      json: {
        error: 'locked',
        message: 'Demasiados intentos fallidos. Probá de nuevo después de las 12:16 UTC.',
        locked_until: '2026-11-30T12:16:00Z',
      },
    }))
    render(<SignIn onSignIn={vi.fn()} />)
    type('Email', 'yo@ejemplo.com')
    type('Contraseña', 'una contraseña larga')
    type('Código del segundo factor', '123456')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Entrar' })))
    expect(screen.getByRole('alert')).toHaveTextContent('12:16 UTC')
  })

  it('entra con un código de recuperación', async () => {
    const calls = gateway(() => ({
      json: { signed_in: true, session_expires_at: '2026-12-07T12:00:00Z' },
    }))
    const onSignIn = vi.fn()
    render(<SignIn onSignIn={onSignIn} />)
    fireEvent.click(screen.getByRole('button', { name: 'Usar un código de recuperación' }))
    type('Email', 'yo@ejemplo.com')
    type('Contraseña', 'una contraseña larga')
    type('Código de recuperación', 'abcd')
    fireEvent.click(screen.getByRole('button', { name: 'Entrar' }))
    expect(screen.getByRole('alert')).toHaveTextContent('16 letras')
    type('Código de recuperación', 'abcd-efgh-ijkl-mnop')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Entrar' })))
    expect(onSignIn).toHaveBeenCalledOnce()
    expect(calls[0]).toEqual({
      path: '/api/v1/auth/login',
      body: {
        email: 'yo@ejemplo.com',
        password: 'una contraseña larga',
        recovery_code: 'abcd-efgh-ijkl-mnop',
      },
    })
  })

  it('sin la clave en el motor avisa que el ingreso no está configurado', () => {
    render(<SignIn onSignIn={vi.fn()} loginAvailable={false} />)
    expect(screen.getByRole('alert')).toHaveTextContent('no está configurado')
  })
})

describe('alta', () => {
  it('código → QR local, contraseña y primer código → códigos de recuperación una vez', async () => {
    const codes = Array.from({ length: 10 }, (_, i) => `AAAA-BBBB-CCCC-DD${'23456722'[i % 8]}${i}`)
    const calls = gateway((path) => {
      if (path.endsWith('/enroll/start'))
        return {
          json: {
            otpauth_uri:
              'otpauth://totp/CFDsTrader:due%C3%B1o?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=CFDsTrader&algorithm=SHA1&digits=6&period=30',
            secret: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
            issuer: 'CFDsTrader',
            account: 'dueño',
          },
        }
      return { json: { recovery_codes: codes, session_expires_at: '2026-12-07T12:00:00Z' } }
    })
    const onSignIn = vi.fn()
    render(<SignIn onSignIn={onSignIn} enrolled={false} />)
    expect(screen.getByRole('heading', { name: 'Dar de alta la cuenta' })).toBeInTheDocument()
    type('Código de alta', 'abcd-efgh-ijkl-mnop-qrst')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Seguir' })))
    expect(calls[0]).toEqual({
      path: '/api/v1/auth/enroll/start',
      body: { code: 'abcd-efgh-ijkl-mnop-qrst' },
    })

    // El QR se dibuja acá (SVG), sin pedir una imagen a otro servicio.
    const qr = screen.getByRole('img', { name: /Código QR/ })
    expect(qr.tagName.toLowerCase()).toBe('svg')
    expect(qr.querySelector('path')?.getAttribute('d')?.length).toBeGreaterThan(100)
    expect(document.querySelector('img[src^="http"]')).toBeNull()
    expect(screen.getByText('GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ')).toBeInTheDocument()

    type('Email', 'yo@ejemplo.com')
    type('Contraseña nueva', 'corta')
    type('Repetir la contraseña', 'corta')
    type('Código de la app', '123456')
    fireEvent.click(screen.getByRole('button', { name: 'Crear la cuenta' }))
    expect(screen.getByRole('alert')).toHaveTextContent('al menos 12')
    type('Contraseña nueva', 'una contraseña larga')
    type('Repetir la contraseña', 'otra contraseña larga')
    fireEvent.click(screen.getByRole('button', { name: 'Crear la cuenta' }))
    expect(screen.getByRole('alert')).toHaveTextContent('no coinciden')
    type('Repetir la contraseña', 'una contraseña larga')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Crear la cuenta' })))
    expect(calls[1]).toEqual({
      path: '/api/v1/auth/enroll/finish',
      body: {
        code: 'abcd-efgh-ijkl-mnop-qrst',
        email: 'yo@ejemplo.com',
        password: 'una contraseña larga',
        totp: '123456',
      },
    })

    const list = screen.getByRole('list', { name: 'Códigos de recuperación' })
    expect(list.querySelectorAll('li')).toHaveLength(10)
    // hay que confirmar que se guardaron
    fireEvent.click(screen.getByRole('button', { name: 'Entrar a la app' }))
    expect(onSignIn).not.toHaveBeenCalled()
    fireEvent.click(screen.getByLabelText('Ya los guardé en un lugar seguro.'))
    fireEvent.click(screen.getByRole('button', { name: 'Entrar a la app' }))
    expect(onSignIn).toHaveBeenCalledOnce()
  })

  it('un código de alta vencido o usado muestra el error', async () => {
    gateway(() => ({
      status: 401,
      json: {
        error: 'invalid_enroll_code',
        message: 'El código de alta no existe, venció o ya se usó.',
      },
    }))
    render(<SignIn onSignIn={vi.fn()} enrolled={false} />)
    type('Código de alta', 'AAAA-BBBB')
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Seguir' })))
    expect(screen.getByRole('alert')).toHaveTextContent('venció o ya se usó')
  })
})

describe('la app y la sesión', () => {
  it('con sesión válida abre la app; sin sesión, el ingreso', async () => {
    gateway(() => ({ json: { ...STATUS, signed_in: true } }))
    render(<App initialStage="signin" />)
    expect(await screen.findByRole('navigation', { name: 'Vistas' })).toBeInTheDocument()
  })

  it('antes del alta (API abierta) entra directo a la app', async () => {
    gateway(() => ({ json: { ...STATUS, enrolled: false, required: false } }))
    render(<App initialStage="signin" />)
    expect(await screen.findByRole('navigation', { name: 'Vistas' })).toBeInTheDocument()
  })

  it('si la API pide sesión, la app vuelve al ingreso', async () => {
    gateway(() => ({ json: STATUS }))
    render(<App initialStage="app" />)
    expect(await screen.findByRole('button', { name: 'Entrar' })).toBeInTheDocument()
  })

  it('un 401 de la API avisa y vuelve al ingreso', async () => {
    gateway(() => ({ json: { ...STATUS, signed_in: true } }))
    render(<App initialStage="app" />)
    await screen.findByRole('navigation', { name: 'Vistas' })
    vi.restoreAllMocks()
    gateway(() => ({ json: STATUS }))
    await act(async () => {
      window.dispatchEvent(new Event(AUTH_REQUIRED_EVENT))
    })
    expect(await screen.findByRole('button', { name: 'Entrar' })).toBeInTheDocument()
  })
})

describe('el aviso de 401', () => {
  it('avisa con un 401 de una ruta protegida, no con uno del ingreso', async () => {
    const real = window.fetch
    window.fetch = vi.fn(async () => new Response('', { status: 401 })) as typeof fetch
    try {
      installAuthWatch()
      const seen = vi.fn()
      window.addEventListener(AUTH_REQUIRED_EVENT, seen)
      await window.fetch('/api/v1/liquidity')
      expect(seen).toHaveBeenCalledTimes(1)
      await window.fetch('/api/v1/auth/login')
      expect(seen).toHaveBeenCalledTimes(1)
      window.removeEventListener(AUTH_REQUIRED_EVENT, seen)
    } finally {
      window.fetch = real
    }
  })
})

describe('Ajustes → Sesión', () => {
  it('cierra esta sesión o todas (con confirmación)', async () => {
    const calls = gateway(() => ({ json: { signed_in: false, session_expires_at: null } }))
    const onSignedOut = vi.fn()
    render(
      <SessionSettings
        status={{ ...STATUS, signed_in: true, session_expires_at: '2026-12-07T12:00:00Z' }}
        onSignedOut={onSignedOut}
        onEnroll={vi.fn()}
      />,
    )
    expect(screen.getByText(/07\/12 12:00 UTC/)).toBeInTheDocument()
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Cerrar sesión' })))
    expect(calls[0].path).toBe('/api/v1/auth/logout')
    fireEvent.click(screen.getByRole('button', { name: 'Cerrar todas las sesiones' }))
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Sí, cerrar todas' })))
    expect(calls[1].path).toBe('/api/v1/auth/logout_all')
    expect(onSignedOut).toHaveBeenCalledTimes(2)
  })

  it('antes del alta lleva al alta', () => {
    const onEnroll = vi.fn()
    render(
      <SessionSettings
        status={{ ...STATUS, enrolled: false, required: false }}
        onSignedOut={vi.fn()}
        onEnroll={onEnroll}
      />,
    )
    expect(screen.getByText(/todavía no está activado/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Dar de alta con un código' }))
    expect(onEnroll).toHaveBeenCalledOnce()
  })
})
