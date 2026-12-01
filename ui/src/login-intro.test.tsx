import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'

import App from '@/App'
import { LOGIN_INTRO_MS, LoginIntro } from '@/components/ui/login-intro'
import { LoginIntroBoundary } from '@/components/ui/login-intro-gate'
import { preloadLoginIntro, utcStamp } from '@/lib/login-intro'

const overlay = () => screen.queryByTestId('login-intro')

/** El gateway simulado (#960): hay cuenta, se pide sesión y el ingreso sale bien. */
function mockAuth() {
  vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
    const url = String(input)
    // las vistas piden sus datos: sin gateway, 404
    if (!url.startsWith('/api/v1/auth/')) return new Response('', { status: 404 })
    const body = url.endsWith('/auth/login')
      ? { signed_in: true, session_expires_at: '2026-12-07T12:00:00Z' }
      : {
          enrolled: true,
          required: true,
          signed_in: false,
          session_expires_at: null,
          login_available: true,
        }
    return new Response(JSON.stringify(body), { status: 200 })
  })
}

async function signIn() {
  fireEvent.change(screen.getByLabelText('Email'), { target: { value: 'a@b.co' } })
  fireEvent.change(screen.getByLabelText('Contraseña'), { target: { value: 'x' } })
  fireEvent.change(screen.getByLabelText('Código del segundo factor'), {
    target: { value: '123456' },
  })
  await act(async () => {
    fireEvent.click(screen.getByRole('button', { name: 'Entrar' }))
  })
}

function reduceMotion() {
  vi.spyOn(window, 'matchMedia').mockImplementation(
    (q: string) =>
      ({
        matches: q.includes('reduce'),
        media: q,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      }) as unknown as MediaQueryList,
  )
}

// el chunk de la animación ya bajado: así se dibuja sin pasar por `Suspense`
beforeAll(() => preloadLoginIntro())

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllEnvs()
})

describe('intro de ingreso (#989)', () => {
  it('aparece al aceptarse el ingreso, sobre la app ya montada, y se va sola', async () => {
    vi.useFakeTimers()
    mockAuth()
    render(<App initialStage="signin" />)
    expect(overlay()).not.toBeInTheDocument()
    await signIn()
    expect(overlay()).toBeInTheDocument()
    expect(screen.getByText('Tocá o presioná una tecla para saltar (Esc)')).toBeInTheDocument()
    // la app ya está montada debajo: no espera a que termine
    expect(screen.getByRole('navigation', { name: 'Vistas' })).toBeInTheDocument()
    act(() => vi.advanceTimersByTime(LOGIN_INTRO_MS + 600))
    expect(overlay()).not.toBeInTheDocument()
  })

  it('dura unos 10 s y sigue en pantalla a mitad de camino', () => {
    expect(LOGIN_INTRO_MS).toBe(10_000)
    vi.useFakeTimers()
    const onDone = vi.fn()
    render(<LoginIntro onDone={onDone} />)
    act(() => vi.advanceTimersByTime(LOGIN_INTRO_MS * 0.7))
    expect(onDone).not.toHaveBeenCalled()
    act(() => vi.advanceTimersByTime(LOGIN_INTRO_MS))
    expect(onDone).toHaveBeenCalledOnce()
  })

  it('Esc la saltea', () => {
    const onDone = vi.fn()
    render(<LoginIntro onDone={onDone} />)
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(onDone).toHaveBeenCalledOnce()
  })

  it('se saltea con un clic, un toque o cualquier tecla', async () => {
    mockAuth()
    render(<App initialStage="signin" />)
    await signIn()
    fireEvent.pointerDown(overlay()!)
    expect(overlay()).not.toBeInTheDocument()

    const onDone = vi.fn()
    render(<LoginIntro onDone={onDone} />)
    fireEvent.keyDown(window, { key: 'a' })
    expect(onDone).toHaveBeenCalledOnce()
  })

  it('con prefers-reduced-motion no aparece ni dibuja', async () => {
    reduceMotion()
    mockAuth()
    render(<App initialStage="signin" />)
    await signIn()
    expect(overlay()).not.toBeInTheDocument()
    expect(screen.getByRole('navigation', { name: 'Vistas' })).toBeInTheDocument()

    const getContext = vi.spyOn(HTMLCanvasElement.prototype, 'getContext')
    getContext.mockClear()

    const onDone = vi.fn()
    render(<LoginIntro onDone={onDone} />)
    expect(onDone).toHaveBeenCalledOnce()
    expect(getContext).not.toHaveBeenCalled()
  })

  it('al desmontar se detiene: cancela el cuadro, el temporizador y las escuchas', () => {
    vi.useFakeTimers()
    const cancel = vi.spyOn(window, 'cancelAnimationFrame')
    const removed = vi.spyOn(window, 'removeEventListener')
    const onDone = vi.fn()
    const { unmount } = render(<LoginIntro onDone={onDone} />)
    unmount()
    expect(cancel).toHaveBeenCalled()
    expect(removed).toHaveBeenCalledWith('keydown', expect.any(Function))
    act(() => vi.advanceTimersByTime(LOGIN_INTRO_MS * 2))
    fireEvent.keyDown(window, { key: 'Enter' })
    expect(onDone).not.toHaveBeenCalled()
  })

  it('si la animación falla, sigue sin intro', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const Broken = () => {
      throw new Error('sin canvas')
    }
    const onDone = vi.fn()
    // el mismo borde que usa la entrada: un hijo que falla cierra la intro
    render(
      <LoginIntroBoundary onError={onDone}>
        <Broken />
      </LoginIntroBoundary>,
    )
    expect(onDone).toHaveBeenCalled()
  })

  it('no aparece al cambiar de vista ni al recargar con la app abierta', () => {
    vi.useFakeTimers()
    render(<App initialStage="app" />)
    expect(overlay()).not.toBeInTheDocument()
    act(() => {
      location.hash = '#graficos'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    expect(overlay()).not.toBeInTheDocument()
  })

  it('no aparece cuando el ingreso se saltea con VITE_SKIP_SIGNIN (e2e)', async () => {
    vi.stubEnv('VITE_SKIP_SIGNIN', '1')
    vi.resetModules()
    const { default: SkippedApp } = await import('@/App')
    render(<SkippedApp />)
    expect(screen.getByRole('navigation', { name: 'Vistas' })).toBeInTheDocument()
    expect(overlay()).not.toBeInTheDocument()
  })

  it('la hora del mensaje de ingreso va en UTC', () => {
    expect(utcStamp(new Date('2026-11-30T23:05:00-03:00'))).toBe('01-12-2026 02:05 UTC')
  })
})
