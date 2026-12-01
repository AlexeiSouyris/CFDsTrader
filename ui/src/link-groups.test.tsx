import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  LINK_EVENT,
  LINK_STORAGE_KEY,
  linkColorOf,
  linkedInstrument,
  nextLinkColor,
  parseLinkState,
  publishLink,
  resetLinkGroups,
  setLinkColor,
} from '@/lib/link-groups'
import { MultichartView } from '@/views/multichart'

const layoutBtn = (name: string) =>
  within(screen.getByRole('group', { name: 'Distribución' })).getByRole('button', { name })
const slots = () => [...document.querySelectorAll<HTMLElement>('[data-chart-slot]')]
const dot = (i: number) =>
  within(slots()[i]).getByRole('button', {
    name: new RegExp(`Grupo de enlace de el gráfico ${i + 1}`),
  })

describe('grupos de enlace (#1073)', () => {
  beforeEach(() => resetLinkGroups())
  afterEach(() => {
    localStorage.clear()
    resetLinkGroups()
  })

  it('el punto rota ninguno → rojo → verde → azul → amarillo → ninguno', () => {
    const seq = [nextLinkColor(null)]
    while (seq.at(-1)) seq.push(nextLinkColor(seq.at(-1)!))
    expect(seq).toEqual(['red', 'green', 'blue', 'yellow', null])
  })

  it('ignora lo guardado roto', () => {
    expect(parseLinkState('x')).toEqual({ panels: {}, last: {} })
    expect(
      parseLinkState({
        panels: { a: 'red', b: 'violeta', c: 3 },
        last: { red: { instrument: 'US100' }, blue: { instrument: '' }, pink: { instrument: 'X' } },
      }),
    ).toEqual({ panels: { a: 'red' }, last: { red: { instrument: 'US100' } } })
  })

  it('publica solo con color, recuerda el último del grupo y lo da al sumarse', () => {
    const seen = vi.fn()
    window.addEventListener(LINK_EVENT, seen)
    publishLink('a', 'US100')
    expect(seen).not.toHaveBeenCalled()

    setLinkColor('a', 'red')
    publishLink('a', 'DE40')
    expect(seen).toHaveBeenCalledTimes(1)
    expect((seen.mock.calls[0][0] as CustomEvent).detail).toEqual({
      instrument: 'DE40',
      color: 'red',
      source: 'a',
    })
    expect(linkedInstrument('red')).toEqual({ instrument: 'DE40' })
    expect(setLinkColor('b', 'red')).toEqual({ instrument: 'DE40' })
    expect(setLinkColor('c', 'blue')).toBeNull()
    window.removeEventListener(LINK_EVENT, seen)

    // se recuerda en el navegador
    expect(JSON.parse(localStorage.getItem(LINK_STORAGE_KEY)!).panels).toEqual({
      a: 'red',
      b: 'red',
      c: 'blue',
    })
    setLinkColor('a', null)
    expect(linkColorOf('a')).toBeNull()
  })

  it('sin almacenamiento anda igual', () => {
    const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    setLinkColor('a', 'green')
    expect(linkColorOf('a')).toBe('green')
    spy.mockRestore()
  })

  it('en el Multigráfico, los del mismo color siguen el instrumento; los otros no', () => {
    render(<MultichartView />)
    fireEvent.click(layoutBtn('4'))
    // 1 y 3 en rojo, 2 en verde, 4 sin grupo
    fireEvent.click(dot(0))
    fireEvent.click(dot(2))
    fireEvent.click(dot(1))
    fireEvent.click(dot(1))
    expect(dot(0)).toHaveAttribute('data-link-dot', 'red')
    expect(dot(1)).toHaveAttribute('data-link-dot', 'green')

    fireEvent.click(within(slots()[0]).getByRole('button', { name: /Gráfico 1/ }))
    fireEvent.change(screen.getByLabelText('Instrumento del gráfico activo'), {
      target: { value: 'US30' },
    })
    const names = () => slots().map((s) => s.getAttribute('aria-label') ?? '')
    expect(names()[0]).toMatch(/US30/)
    expect(names()[2]).toMatch(/US30/)
    expect(names()[1]).not.toMatch(/US30/)
    expect(names()[1]).toMatch(/DE40/)
  })
})
