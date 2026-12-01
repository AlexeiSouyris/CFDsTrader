/**
 * Grupos de enlace (#1073), como en Bloomberg: cada gráfico o panel tiene un punto de color
 * (ninguno, rojo, verde, azul o amarillo). Al cambiar el instrumento en uno, los demás del mismo
 * color lo siguen (Gráficos, Multigráfico, Terminal y Estudios). Solo navegación de la interfaz:
 * no pide ni calcula nada.
 *
 * Se recuerda en este navegador el color de cada panel y el último instrumento de cada color (un
 * panel que se suma a un color toma el instrumento del grupo). Sin `localStorage` todo anda igual,
 * solo no se recuerda.
 */
import { useSyncExternalStore } from 'react'

export const LINK_COLORS = ['red', 'green', 'blue', 'yellow'] as const
export type LinkColor = (typeof LINK_COLORS)[number]
/** `null`: sin grupo. */
export type LinkChoice = LinkColor | null

export const LINK_LABEL: Record<LinkColor, string> = {
  red: 'rojo',
  green: 'verde',
  blue: 'azul',
  yellow: 'amarillo',
}
/** El color del punto (fijo en los dos temas, como en una terminal). */
export const LINK_HEX: Record<LinkColor, string> = {
  red: '#ef4444',
  green: '#22c55e',
  blue: '#3b82f6',
  yellow: '#eab308',
}

export type LinkedInstrument = { instrument: string; feed?: 'ibkr' }
type State = {
  panels: Readonly<Record<string, LinkColor>>
  last: Readonly<Partial<Record<LinkColor, LinkedInstrument>>>
}

export const LINK_STORAGE_KEY = 'cfdstrader.link-groups'
/** El evento con el instrumento nuevo de un grupo: `{ color, instrument, feed, source }`. */
export const LINK_EVENT = 'cfdstrader:link-instrument'
export type LinkEventDetail = LinkedInstrument & { color: LinkColor; source: string }

const isColor = (v: unknown): v is LinkColor =>
  typeof v === 'string' && (LINK_COLORS as readonly string[]).includes(v)

const parseInstrument = (v: unknown): LinkedInstrument | null => {
  if (!v || typeof v !== 'object') return null
  const o = v as Partial<LinkedInstrument>
  if (typeof o.instrument !== 'string' || !o.instrument) return null
  return o.feed === 'ibkr'
    ? { instrument: o.instrument, feed: 'ibkr' }
    : { instrument: o.instrument }
}

/** Lo guardado que sirve; lo roto se ignora. */
export function parseLinkState(raw: unknown): State {
  const o = raw && typeof raw === 'object' ? (raw as Partial<Record<keyof State, unknown>>) : {}
  const panels: Record<string, LinkColor> = {}
  if (o.panels && typeof o.panels === 'object')
    for (const [k, v] of Object.entries(o.panels)) if (isColor(v)) panels[k] = v
  const last: Partial<Record<LinkColor, LinkedInstrument>> = {}
  if (o.last && typeof o.last === 'object')
    for (const [k, v] of Object.entries(o.last)) {
      const i = parseInstrument(v)
      if (isColor(k) && i) last[k] = i
    }
  return { panels, last }
}

function load(): State {
  try {
    return parseLinkState(JSON.parse(localStorage.getItem(LINK_STORAGE_KEY) ?? 'null'))
  } catch {
    return { panels: {}, last: {} }
  }
}

let state: State | null = null
const listeners = new Set<() => void>()
const current = () => (state ??= load())

function commit(next: State) {
  state = next
  try {
    localStorage.setItem(LINK_STORAGE_KEY, JSON.stringify(next))
  } catch {
    // modo privado o almacenamiento bloqueado: vale para esta visita
  }
  listeners.forEach((l) => l())
}

/** Vuelve a leer lo guardado (para los tests). */
export function resetLinkGroups() {
  state = null
  listeners.forEach((l) => l())
}

/** El color de un panel, o `null`. */
export const linkColorOf = (panel: string): LinkChoice => current().panels[panel] ?? null

/** El último instrumento de un color, si hay. */
export const linkedInstrument = (color: LinkColor): LinkedInstrument | null =>
  current().last[color] ?? null

/**
 * Pone un panel en un color (o lo saca con `null`). Devuelve el instrumento del grupo, si ya tenía
 * uno, para que el panel lo tome.
 */
export function setLinkColor(panel: string, color: LinkChoice): LinkedInstrument | null {
  const s = current()
  const panels = { ...s.panels }
  if (color) panels[panel] = color
  else delete panels[panel]
  commit({ ...s, panels })
  return color ? (s.last[color] ?? null) : null
}

/** El color que sigue al tocar el punto: ninguno → rojo → verde → azul → amarillo → ninguno. */
export const nextLinkColor = (c: LinkChoice): LinkChoice =>
  c === null ? LINK_COLORS[0] : (LINK_COLORS[LINK_COLORS.indexOf(c) + 1] ?? null)

/**
 * El panel `source` cambió de instrumento: si tiene color, avisa a los demás del mismo color y lo
 * guarda como el instrumento del grupo. Sin color no hace nada.
 */
export function publishLink(source: string, instrument: string, feed?: 'ibkr') {
  const color = linkColorOf(source)
  if (!color) return
  const s = current()
  const item: LinkedInstrument = feed ? { instrument, feed } : { instrument }
  commit({ ...s, last: { ...s.last, [color]: item } })
  window.dispatchEvent(
    new CustomEvent<LinkEventDetail>(LINK_EVENT, { detail: { ...item, color, source } }),
  )
}

/**
 * Escucha los cambios de instrumento de los grupos. `handler` recibe el aviso solo si no lo mandó
 * el mismo panel; cada vista decide qué paneles suyos tienen ese color.
 */
export function onLinkInstrument(handler: (d: LinkEventDetail) => void): () => void {
  const on = (e: Event) => handler((e as CustomEvent<LinkEventDetail>).detail)
  window.addEventListener(LINK_EVENT, on)
  return () => window.removeEventListener(LINK_EVENT, on)
}

const subscribe = (l: () => void) => {
  listeners.add(l)
  return () => listeners.delete(l)
}

/** Los colores de todos los paneles, y se vuelve a dibujar cuando cambian. */
export function useLinkColors(): Readonly<Record<string, LinkColor>> {
  return useSyncExternalStore(
    subscribe,
    () => current().panels,
    () => current().panels,
  )
}
