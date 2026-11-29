import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach, beforeAll, vi } from 'vitest'

import { clearRemoteCache } from '@/lib/liquidity-api'
import { preloadAllViews } from '@/views/lazy'

afterEach(() => {
  cleanup()
  // los pedidos compartidos (#886) no pasan de un caso al siguiente
  clearRemoteCache()
  history.replaceState(null, '', '/')
})

// jsdom no trae estas APIs del navegador: se simulan lo mínimo para que los componentes monten.
Object.defineProperty(window, 'matchMedia', {
  writable: true,
  value: (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }),
})
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver
// sin WebGL en jsdom: el fondo usa su degradé de CSS
HTMLCanvasElement.prototype.getContext = vi.fn(() => null) as never
window.scrollTo = vi.fn() as never

// Las vistas van en chunks aparte (#886): se precargan para que los tests las dibujen sin esperar a
// `Suspense`. En `beforeAll` y no al cargar este archivo: así los `vi.mock` de cada test ya rigen.
beforeAll(() => preloadAllViews())
