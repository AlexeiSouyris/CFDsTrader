/**
 * Entrada a la intro de ingreso (#989), liviana y en el paquete principal: la animación
 * (`login-intro.tsx`) va en un chunk aparte que se baja mientras la persona está en el ingreso.
 *
 * - Con `prefers-reduced-motion` no se muestra (`loginIntroWanted`, en `lib/login-intro.ts`).
 * - Si el chunk no baja o la animación falla, termina enseguida: nunca deja la app tapada.
 * - Mientras baja, una capa oscura que también se saltea, con un tope de 3 s.
 */
import { Component, Suspense, useEffect, useRef, type ReactNode } from 'react'

import { LoginIntroLazy as LoginIntro } from '@/lib/login-intro'

/** Tope de espera del chunk antes de seguir sin intro. */
export const LOGIN_INTRO_LOAD_MS = 3000

/** Si algo adentro falla (chunk o dibujo), avisa para seguir sin intro. */
export class LoginIntroBoundary extends Component<
  { onError: () => void; children: ReactNode },
  { failed: boolean }
> {
  state = { failed: false }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  componentDidCatch() {
    this.props.onError()
  }
  render() {
    return this.state.failed ? null : this.props.children
  }
}

function Waiting({ onDone }: { onDone: () => void }) {
  const done = useRef(onDone)
  useEffect(() => {
    done.current = onDone
  }, [onDone])
  useEffect(() => {
    const t = window.setTimeout(() => done.current(), LOGIN_INTRO_LOAD_MS)
    const onKey = () => done.current()
    window.addEventListener('keydown', onKey)
    return () => {
      window.clearTimeout(t)
      window.removeEventListener('keydown', onKey)
    }
  }, [])
  return (
    <div
      data-testid="login-intro-wait"
      data-theme="dark"
      aria-hidden="true"
      onPointerDown={() => done.current()}
      className="fixed inset-0 z-[100] bg-background"
    />
  )
}

export function LoginIntroGate({ onDone }: { onDone: () => void }) {
  return (
    <LoginIntroBoundary onError={onDone}>
      <Suspense fallback={<Waiting onDone={onDone} />}>
        <LoginIntro onDone={onDone} />
      </Suspense>
    </LoginIntroBoundary>
  )
}
