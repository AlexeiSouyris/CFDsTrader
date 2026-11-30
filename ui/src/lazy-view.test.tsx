import { render, screen } from '@testing-library/react'
import { Suspense } from 'react'
import { describe, expect, it, vi } from 'vitest'

import { lazyView } from '@/lib/lazy-view'

const Hola = ({ name }: { name: string }) => <p>hola {name}</p>

describe('vistas diferidas (#886)', () => {
  it('antes de bajarse pasa por Suspense y después se dibuja', async () => {
    const View = lazyView(() => Promise.resolve(Hola))
    render(
      <Suspense fallback={<p>cargando</p>}>
        <View name="ana" />
      </Suspense>,
    )
    expect(screen.getByText('cargando')).toBeInTheDocument()
    expect(await screen.findByText('hola ana')).toBeInTheDocument()
  })

  it('precargada, se dibuja enseguida y el módulo se pide una sola vez', async () => {
    const load = vi.fn(() => Promise.resolve(Hola))
    const View = lazyView(load)
    await Promise.all([View.preload(), View.preload()])
    render(
      <Suspense fallback={<p>cargando</p>}>
        <View name="beto" />
      </Suspense>,
    )
    expect(screen.getByText('hola beto')).toBeInTheDocument()
    expect(load).toHaveBeenCalledTimes(1)
  })

  it('si la descarga falla, el próximo intento la vuelve a pedir', async () => {
    const load = vi
      .fn<() => Promise<typeof Hola>>()
      .mockRejectedValueOnce(new Error('sin red'))
      .mockResolvedValueOnce(Hola)
    const View = lazyView(load)
    await expect(View.preload()).rejects.toThrow('sin red')
    await View.preload()
    expect(load).toHaveBeenCalledTimes(2)
  })
})
