/**
 * Fondo animado de la app (#1027): decorativo, sin vidrio, quieto con `prefers-reduced-motion` y
 * en pausa con la pestaña oculta.
 */
import { render } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { Backdrop } from '@/components/ui/backdrop'

/** Un contexto 2D falso: solo lo que usa el fondo. */
const fakeCtx = () =>
  ({
    setTransform: vi.fn(),
    clearRect: vi.fn(),
    fillRect: vi.fn(),
    globalAlpha: 1,
    fillStyle: '',
  }) as unknown as CanvasRenderingContext2D

const media = (reduce: boolean) =>
  vi.spyOn(window, 'matchMedia').mockImplementation(
    (q: string) =>
      ({
        matches: reduce && q.includes('reduce'),
        media: q,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      }) as unknown as MediaQueryList,
  )

describe('fondo de la app (#1027)', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('es decorativo: oculto para el lector y sin recibir clics', () => {
    const { container } = render(<Backdrop />)
    const canvas = container.querySelector('canvas[data-backdrop]')!
    expect(canvas).toHaveAttribute('aria-hidden', 'true')
    expect(canvas.className).toContain('pointer-events-none')
  })

  it('sin canvas no anima ni falla', () => {
    const raf = vi.spyOn(window, 'requestAnimationFrame')
    render(<Backdrop />)
    expect(raf).not.toHaveBeenCalled()
  })

  it('con menos movimiento dibuja un solo cuadro y no anima', () => {
    media(true)
    const ctx = fakeCtx()
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as never)
    const raf = vi.spyOn(window, 'requestAnimationFrame')
    render(<Backdrop />)
    expect(ctx.clearRect).toHaveBeenCalledOnce()
    expect(raf).not.toHaveBeenCalled()
  })

  it('con la pestaña oculta no pide cuadros; al volver, sí', () => {
    media(false)
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(fakeCtx() as never)
    const raf = vi.spyOn(window, 'requestAnimationFrame').mockReturnValue(1)
    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    render(<Backdrop />)
    expect(raf).not.toHaveBeenCalled()
    hidden.mockReturnValue(false)
    document.dispatchEvent(new Event('visibilitychange'))
    expect(raf).toHaveBeenCalledOnce()
  })
})
