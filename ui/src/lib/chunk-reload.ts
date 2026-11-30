/**
 * Si falla la carga de una parte de la app (#988). Las vistas van en chunks aparte (#886): si el
 * navegador quedó con un `index.html` viejo (un build nuevo, o el gateway reiniciándose y el
 * service worker sirviendo la página guardada), el chunk que pide puede no existir más. En vez de
 * dejar la pantalla en negro: se recarga **una sola vez** (con una marca en `sessionStorage` para
 * no entrar en bucle) y, si vuelve a fallar, la vista muestra un aviso con «Recargar».
 */

/** Marca de la última recarga automática (milisegundos), por pestaña. */
export const RELOAD_KEY = 'cfds.chunk-reload'
/** Dentro de esta ventana no se recarga sola de nuevo: si ya se recargó y sigue fallando, aviso. */
export const RELOAD_WINDOW_MS = 60_000

const PATTERNS = [
  /failed to fetch dynamically imported module/i,
  /error loading dynamically imported module/i,
  /importing a module script failed/i,
  /unable to preload css/i,
  /loading (css )?chunk .* failed/i,
  /is not a valid javascript mime type/i,
]

/** ¿El error es que no se pudo bajar un módulo de la app (y no un error de la vista)? */
export function isChunkLoadError(error: unknown): boolean {
  if (!(error instanceof Error)) return false
  if (error.name === 'ChunkLoadError') return true
  return PATTERNS.some((p) => p.test(error.message))
}

/**
 * ¿Toca recargar sola? Sí, si no hubo otra recarga automática en el último minuto, y deja la marca.
 * Sin `sessionStorage` (bloqueado) no recarga nunca: mejor el aviso que un posible bucle.
 */
export function claimReload(now: number = Date.now()): boolean {
  try {
    const last = Number(sessionStorage.getItem(RELOAD_KEY))
    if (Number.isFinite(last) && last > 0 && now - last >= 0 && now - last < RELOAD_WINDOW_MS) {
      return false
    }
    sessionStorage.setItem(RELOAD_KEY, String(now))
    return true
  } catch {
    return false
  }
}

/** Lo que toca el navegador; se reemplaza en las pruebas (jsdom no navega). */
export const browser = {
  reload: () => location.reload(),
}

const CACHE_PREFIX = 'cfds-shell-'

/**
 * Antes de recargar, que el service worker no vuelva a servir el armazón viejo: se borran sus
 * cachés (`public/sw.js`) y se le pide que busque una versión nueva. Con tope de tiempo: si algo
 * se cuelga, se recarga igual.
 */
export async function clearShellCache(timeoutMs = 1500): Promise<void> {
  const work = (async () => {
    try {
      if (typeof caches !== 'undefined') {
        const keys = await caches.keys()
        await Promise.all(
          keys.filter((k) => k.startsWith(CACHE_PREFIX)).map((k) => caches.delete(k)),
        )
      }
    } catch {
      // sin acceso a la caché: se recarga igual
    }
    try {
      const reg = await navigator.serviceWorker?.getRegistration()
      await reg?.update()
    } catch {
      // sin service worker o sin red: se recarga igual
    }
  })()
  await Promise.race([work, new Promise<void>((r) => setTimeout(r, timeoutMs))])
}

/** Recargar ya (el botón «Recargar»): limpia la caché del armazón y recarga, sin marca. */
export async function hardReload(): Promise<void> {
  await clearShellCache()
  browser.reload()
}

/**
 * Ante un chunk que no carga: si corresponde, limpia la caché y recarga sola y devuelve `true`. Si
 * ya se recargó hace poco (o no se puede guardar la marca), devuelve `false` y se muestra el aviso.
 */
export function reloadOnce(): boolean {
  if (!claimReload()) return false
  void hardReload()
  return true
}
