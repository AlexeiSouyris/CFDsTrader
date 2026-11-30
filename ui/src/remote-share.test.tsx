import { act, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { useRemote } from '@/lib/liquidity-api'

function Reader({
  load,
  every,
  nonce,
  label = 'r',
}: {
  load: (s: AbortSignal) => Promise<string>
  every?: number
  nonce?: number
  label?: string
}) {
  const r = useRemote('clave', load, every, nonce)
  return <p data-testid={label}>{r.status === 'ok' ? r.data : r.status}</p>
}

const setHidden = (hidden: boolean) => {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => (hidden ? 'hidden' : 'visible'),
  })
  document.dispatchEvent(new Event('visibilitychange'))
}

describe('pedidos compartidos de useRemote (#886)', () => {
  afterEach(() => {
    vi.useRealTimers()
    setHidden(false)
  })

  it('varios componentes con la misma clave hacen un solo pedido', async () => {
    const load = vi.fn(() => Promise.resolve('dato'))
    render(
      <>
        <Reader load={load} label="a" />
        <Reader load={load} label="b" />
        <Reader load={load} label="c" />
      </>,
    )
    expect(await screen.findAllByText('dato')).toHaveLength(3)
    expect(load).toHaveBeenCalledTimes(1)
  })

  it('al volver a montar se ve enseguida lo último que llegó', async () => {
    const load = vi.fn(() => Promise.resolve('dato'))
    const { unmount } = render(<Reader load={load} />)
    await screen.findByText('dato')
    unmount()
    render(<Reader load={load} />)
    expect(screen.getByTestId('r')).toHaveTextContent('dato')
  })

  it('un nonce nuevo vuelve a pedir aunque haya algo reciente', async () => {
    let n = 0
    const load = vi.fn(() => Promise.resolve(`dato ${++n}`))
    const { rerender } = render(<Reader load={load} nonce={0} />)
    await screen.findByText('dato 1')
    rerender(<Reader load={load} nonce={1} />)
    await screen.findByText('dato 2')
    expect(load).toHaveBeenCalledTimes(2)
  })

  it('con la pestaña oculta no sondea; al volver, pide', async () => {
    vi.useFakeTimers()
    const load = vi.fn(() => Promise.resolve('dato'))
    render(<Reader load={load} every={10_000} />)
    await act(async () => {})
    expect(load).toHaveBeenCalledTimes(1)
    setHidden(true)
    await act(async () => {
      vi.advanceTimersByTime(35_000)
    })
    expect(load).toHaveBeenCalledTimes(1)
    await act(async () => setHidden(false))
    expect(load).toHaveBeenCalledTimes(2)
  })

  it('si el pedido compartido falla, cada uno lo muestra como error', async () => {
    const load = vi.fn(() => Promise.reject(new Error('el gateway respondió 502')))
    render(
      <>
        <Reader load={load} label="a" />
        <Reader load={load} label="b" />
      </>,
    )
    expect(await screen.findAllByText('error')).toHaveLength(2)
    expect(load).toHaveBeenCalledTimes(1)
  })
})
