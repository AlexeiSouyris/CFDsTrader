/**
 * El menú por grupos (#992): Inicio solo arriba y Aprender, Operar (simulación), Analizar y
 * Mercado; grupos plegables que se recuerdan en el navegador; Energía como sección propia; y todas
 * las direcciones (#hash) de siempre siguen abriendo su vista.
 */
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import App from '@/App'
import { loadCollapsed, NAV_COLLAPSED_KEY, saveCollapsed } from '@/lib/nav-collapse'
import { FKEYS, groupOf, MENU_GROUPS, NAV_GROUPS, sectionOf, VIEWS } from '@/views/nav'

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  localStorage.clear()
  history.replaceState(null, '', '/')
})

const offline = () =>
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('', { status: 503 })),
  )

const side = () => screen.getByRole('navigation', { name: 'Accesos' })
const groupToggle = (title: string) => within(side()).getByRole('button', { name: title })

describe('los grupos del menú (#992)', () => {
  it('siguen el orden que eligió el dueño', () => {
    expect(NAV_GROUPS.map((g) => [g.title ?? null, g.items.map((i) => i.id)])).toEqual([
      [null, ['inicio']],
      ['Aprender', ['academia', 'replay', 'crisis', 'ysi', 'glosario']],
      ['Operar (simulación)', ['terminal', 'graficos', 'operaciones', 'competencia']],
      ['Analizar', ['backtest', 'laboratorio', 'investigacion', 'liquidez', 'estudios']],
      ['Mercado', ['noticias', 'energia', 'sala', 'brief', 'fondo']],
    ])
    expect(sectionOf('multigrafico')).toBe('graficos')
    expect(sectionOf('performance')).toBe('investigacion')
    expect(sectionOf('propuestas')).toBe('investigacion')
    expect(groupOf('multigrafico')).toBe('operar')
    expect(groupOf('energia')).toBe('mercado')
  })

  it('cada vista está una sola vez en el menú y VIEWS sigue el mismo orden', () => {
    const flat = MENU_GROUPS.flatMap((i) => [i.id, ...i.children])
    expect(flat).toHaveLength(new Set(flat).size)
    expect(flat).toEqual(VIEWS.map((v) => v.id))
  })

  it('los atajos de función no cambian y se listan en el orden del menú', () => {
    expect(Object.entries(FKEYS)).toEqual([
      ['inicio', 'F1'],
      ['academia', 'F10'],
      ['terminal', 'F2'],
      ['graficos', 'F3'],
      ['operaciones', 'F8'],
      ['competencia', 'F9'],
      ['investigacion', 'F4'],
      ['noticias', 'F6'],
      ['fondo', 'F7'],
    ])
  })

  it('la barra lateral muestra cada grupo con su título y sus vistas', () => {
    offline()
    render(<App initialStage="app" />)
    const operate = within(side()).getByRole('group', { name: 'Operar (simulación)' })
    expect(
      within(operate)
        .getAllByRole('link')
        .map((a) => a.textContent),
    ).toEqual(['TerminalF2', 'GráficosF3', 'Multigráfico', 'DiarioF8', 'TrofeosF9'])
    const market = within(side()).getByRole('group', { name: 'Mercado' })
    expect(within(market).getByRole('link', { name: /Energía/ })).toHaveAttribute(
      'href',
      '#energia',
    )
  })

  it('la paleta lista las vistas en el orden del menú, con su grupo', () => {
    offline()
    render(<App initialStage="app" />)
    fireEvent.keyDown(window, { key: 'k', metaKey: true })
    const dialog = screen.getByRole('dialog', { name: 'Paleta de comandos' })
    const views = within(dialog).getByRole('group', { name: 'Vistas' })
    const names = within(views)
      .getAllByRole('option')
      .map((o) => o.textContent ?? '')
    expect(names.findIndex((t) => t.startsWith('Academia'))).toBeLessThan(
      names.findIndex((t) => t.startsWith('Terminal')),
    )
    expect(names.find((t) => t.startsWith('Energía'))).toContain('Mercado ·')
  })
})

describe('grupos plegables, recordados en el navegador (#992)', () => {
  it('plegar un grupo se guarda y vale al volver a abrir la app', () => {
    offline()
    const { unmount } = render(<App initialStage="app" />)
    const toggle = groupToggle('Mercado')
    expect(toggle).toHaveAttribute('aria-expanded', 'true')
    fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(document.getElementById(toggle.getAttribute('aria-controls')!)).toHaveAttribute(
      'data-collapsed',
    )
    expect(JSON.parse(localStorage.getItem(NAV_COLLAPSED_KEY)!)).toEqual(['mercado'])
    unmount()
    render(<App initialStage="app" />)
    expect(groupToggle('Mercado')).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(groupToggle('Mercado'))
    expect(groupToggle('Mercado')).toHaveAttribute('aria-expanded', 'true')
    expect(loadCollapsed()).toEqual([])
  })

  it('el grupo de la vista abierta se ve siempre abierto', () => {
    offline()
    saveCollapsed(['aprender', 'analizar'])
    history.replaceState(null, '', '/#performance')
    render(<App initialStage="app" />)
    expect(groupToggle('Analizar')).toHaveAttribute('aria-expanded', 'true')
    expect(groupToggle('Aprender')).toHaveAttribute('aria-expanded', 'false')
    // no se pliega mientras su vista está abierta
    fireEvent.click(groupToggle('Analizar'))
    expect(groupToggle('Analizar')).toHaveAttribute('aria-expanded', 'true')
    // al ir a una vista de un grupo plegado, ese grupo se abre
    act(() => {
      history.pushState(null, '', '#glosario')
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    expect(groupToggle('Aprender')).toHaveAttribute('aria-expanded', 'true')
  })

  it('sin almacenamiento todo sigue andando: arranca abierto y pliega para esta visita', () => {
    offline()
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    expect(loadCollapsed()).toEqual([])
    expect(() => saveCollapsed(['mercado'])).not.toThrow()
    render(<App initialStage="app" />)
    expect(groupToggle('Mercado')).toHaveAttribute('aria-expanded', 'true')
    fireEvent.click(groupToggle('Mercado'))
    expect(groupToggle('Mercado')).toHaveAttribute('aria-expanded', 'false')
  })

  it('un valor guardado roto se ignora', () => {
    localStorage.setItem(NAV_COLLAPSED_KEY, '{no es json')
    expect(loadCollapsed()).toEqual([])
    localStorage.setItem(NAV_COLLAPSED_KEY, JSON.stringify(['mercado', 3, null]))
    expect(loadCollapsed()).toEqual(['mercado'])
  })
})

describe('las direcciones de siempre (#992)', () => {
  it.each(VIEWS.map((v) => [v.id, v.label]))('#%s abre «%s»', (id, label) => {
    offline()
    history.replaceState(null, '', `/#${id}`)
    render(<App initialStage="app" />)
    expect(screen.getByRole('heading', { level: 1, name: label })).toBeInTheDocument()
  })

  it('la pestaña Energía de la Terminal lleva a la sección Energía', () => {
    offline()
    history.replaceState(null, '', '/#terminal')
    render(<App initialStage="app" />)
    fireEvent.click(screen.getByRole('tab', { name: /^Energía/ }))
    expect(screen.getByRole('link', { name: 'Abrir Energía →' })).toHaveAttribute(
      'href',
      '#energia',
    )
  })
})
