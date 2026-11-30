import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { Suspense } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { ViewErrorBoundary } from '@/components/ui/view-error'
import {
  browser,
  claimReload,
  isChunkLoadError,
  RELOAD_KEY,
  RELOAD_WINDOW_MS,
  reloadOnce,
} from '@/lib/chunk-reload'
import { lazyView } from '@/lib/lazy-view'

const chunkError = () =>
  new TypeError('Failed to fetch dynamically imported module: http://x/assets/journal-abc.js')

let reload: ReturnType<typeof vi.fn<() => void>>

beforeEach(() => {
  sessionStorage.clear()
  reload = vi.fn<() => void>()
  vi.spyOn(browser, 'reload').mockImplementation(reload)
  vi.spyOn(console, 'error').mockImplementation(() => {})
})

afterEach(() => {
  vi.restoreAllMocks()
  sessionStorage.clear()
})

describe('chunk que no carga (#988)', () => {
  it('reconoce los errores de carga de módulos de cada navegador', () => {
    expect(isChunkLoadError(chunkError())).toBe(true)
    expect(isChunkLoadError(new TypeError('error loading dynamically imported module'))).toBe(true)
    expect(isChunkLoadError(new TypeError('Importing a module script failed.'))).toBe(true)
    expect(isChunkLoadError(new Error('Unable to preload CSS for /assets/a.css'))).toBe(true)
    expect(isChunkLoadError(Object.assign(new Error('x'), { name: 'ChunkLoadError' }))).toBe(true)
    expect(isChunkLoadError(new Error('cannot read properties of undefined'))).toBe(false)
    expect(isChunkLoadError('Failed to fetch dynamically imported module')).toBe(false)
  })

  it('recarga una sola vez por minuto: la marca evita el bucle', () => {
    expect(claimReload(1_000_000)).toBe(true)
    expect(sessionStorage.getItem(RELOAD_KEY)).toBe('1000000')
    expect(claimReload(1_000_000 + 5_000)).toBe(false)
    expect(claimReload(1_000_000 + RELOAD_WINDOW_MS)).toBe(true)
  })

  it('sin sessionStorage no recarga nunca (mejor el aviso que un bucle)', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    expect(claimReload()).toBe(false)
    expect(reloadOnce()).toBe(false)
    expect(reload).not.toHaveBeenCalled()
  })

  it('la primera vez que falla una vista, limpia la caché del armazón y recarga sola', async () => {
    const View = lazyView<object>(() => Promise.reject(chunkError()))
    render(
      <ViewErrorBoundary>
        <Suspense fallback={<p>cargando</p>}>
          <View />
        </Suspense>
      </ViewErrorBoundary>,
    )
    await waitFor(() => expect(reload).toHaveBeenCalledTimes(1))
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
    expect(sessionStorage.getItem(RELOAD_KEY)).not.toBeNull()
  })

  it('si ya se recargó y sigue fallando, muestra el aviso con «Recargar» (no pantalla en negro)', async () => {
    sessionStorage.setItem(RELOAD_KEY, String(Date.now()))
    const View = lazyView<object>(() => Promise.reject(chunkError()))
    render(
      <ViewErrorBoundary>
        <Suspense fallback={<p>cargando</p>}>
          <View />
        </Suspense>
      </ViewErrorBoundary>,
    )
    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('No se pudo cargar esta parte de la app')
    expect(reload).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: 'Recargar' }))
    await waitFor(() => expect(reload).toHaveBeenCalledTimes(1))
  })

  it('un error que no es de carga muestra el aviso sin recargar sola', async () => {
    const Broken = () => {
      throw new Error('se rompió la vista')
    }
    render(
      <ViewErrorBoundary>
        <Broken />
      </ViewErrorBoundary>,
    )
    expect(await screen.findByRole('alert')).toHaveTextContent('Esta vista no se pudo mostrar')
    expect(reload).not.toHaveBeenCalled()
    expect(sessionStorage.getItem(RELOAD_KEY)).toBeNull()
  })
})
