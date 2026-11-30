/**
 * Carga diferida de una vista (#886): cada vista va en su propio chunk y se baja recién cuando se
 * abre (o cuando el navegador queda libre, con `preload`). Así la primera pantalla no espera a que
 * se baje e interprete la app entera.
 *
 * Diferencia con `React.lazy` solo: una vez bajado el módulo, la vista se dibuja directo, sin pasar
 * por `Suspense`. Por eso, después de `preload`, cambiar de pestaña no muestra ni un cuadro vacío.
 */
import { createElement, lazy, type ComponentType } from 'react'

export type LazyView<P> = ComponentType<P> & {
  /** baja el módulo de la vista sin dibujarla */
  preload: () => Promise<void>
}

export function lazyView<P extends object>(load: () => Promise<ComponentType<P>>): LazyView<P> {
  let loaded: ComponentType<P> | null = null
  let pending: Promise<ComponentType<P>> | null = null
  const fetchOnce = () =>
    (pending ??= load().then(
      (c) => (loaded = c),
      (e: unknown) => {
        // si falla (red), el próximo intento vuelve a pedirla
        pending = null
        throw e
      },
    ))
  const Deferred = lazy(() => fetchOnce().then((c) => ({ default: c })))
  const View = (props: P) => createElement(loaded ?? Deferred, props)
  View.preload = () => fetchOnce().then(() => undefined)
  return View
}

/** Corre `fn` cuando el navegador queda libre (o enseguida, si no tiene `requestIdleCallback`). */
export function whenIdle(fn: () => void): () => void {
  if (typeof window === 'undefined') return () => {}
  if ('requestIdleCallback' in window) {
    const id = window.requestIdleCallback(fn, { timeout: 4000 })
    return () => window.cancelIdleCallback(id)
  }
  const id = setTimeout(fn, 1500)
  return () => clearTimeout(id)
}
