/**
 * Pedido al motor de un widget de lección (#925): vuelve a pedir cuando cambia `key`, con una espera
 * corta desde el último cambio, y descarta la respuesta de un pedido viejo. `key` vacío = falta algo
 * por escribir (no se pide nada).
 */
import { useEffect, useState } from 'react'

export const ENGINE_DEBOUNCE_MS = 300

export type EngineState<T> =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; data: T }

export function useEngine<T>(
  key: string,
  load: (signal: AbortSignal) => Promise<T>,
  delay = ENGINE_DEBOUNCE_MS,
): EngineState<T> {
  const [state, setState] = useState<{ key: string; s: EngineState<T> }>({
    key: '',
    s: { status: 'idle' },
  })
  useEffect(() => {
    if (!key) return
    const ctrl = new AbortController()
    const timer = window.setTimeout(() => {
      load(ctrl.signal).then(
        (data) => setState({ key, s: { status: 'ok', data } }),
        (e: unknown) => {
          if (!ctrl.signal.aborted)
            setState({
              key,
              s: { status: 'error', message: e instanceof Error ? e.message : String(e) },
            })
        },
      )
    }, delay)
    return () => {
      window.clearTimeout(timer)
      ctrl.abort()
    }
    // `load` cambia en cada render; `key` resume todo lo que pide
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, delay])
  if (!key) return { status: 'idle' }
  return state.key === key ? state.s : { status: 'loading' }
}
