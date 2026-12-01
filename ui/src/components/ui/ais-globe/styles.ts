/**
 * Estilos del globo AIS (#1035, #1077): colores y nombres de cada categoría de buque, de los
 * estados de los pasos y de los puertos, y el ícono plano del casco (el mismo en el globo y en la
 * leyenda). Colores apagados, sin neón; el crudo sigue en rojo claro. Solo dibujo.
 */
import { CATEGORIES } from '@/lib/ais-contracts'
import type { AisVessel, Category, ChokepointState, PortKind } from '@/lib/ais-contracts'

/** Colores y nombres de cada categoría. Los petroleros de crudo, en rojo. */
export const CATEGORY_STYLE: Record<Category, { label: string; color: string; short: string }> = {
  tanker_crude: { label: 'Petrolero de crudo', color: '#e03131', short: 'Crudo' },
  tanker_product: { label: 'Petrolero de productos', color: '#e07b39', short: 'Productos' },
  tanker: { label: 'Buque tanque (sin separar)', color: '#d4506a', short: 'Tanque' },
  gas_lng: { label: 'Gasero GNL', color: '#3d9fd1', short: 'GNL' },
  gas_lpg: { label: 'Gasero GLP', color: '#8f7cc9', short: 'GLP' },
  container_ulcv: { label: 'Portacontenedores ULCV (≥ 366 m)', color: '#d1ac3f', short: 'ULCV' },
  container: { label: 'Portacontenedores', color: '#c98f4b', short: 'Contenedores' },
  bulk: { label: 'Granelero', color: '#82a85c', short: 'Granel' },
  general_cargo: { label: 'Carga general', color: '#4ea595', short: 'Carga general' },
  cargo: { label: 'Carga (sin separar)', color: '#95a0ae', short: 'Carga' },
  other: { label: 'Otro', color: '#76808e', short: 'Otro' },
}

export const UNCLASSIFIED = { label: 'Sin clasificar todavía', color: '#bcc2ca', short: '¿?' }

export const STATE_STYLE: Record<ChokepointState, { label: string; color: string }> = {
  normal: { label: 'normal', color: '#4fa883' },
  reducido: { label: 'reducido', color: '#d39b36' },
  casi_cerrado: { label: 'casi cerrado', color: '#d2493d' },
  sin_datos: { label: 'sin datos', color: '#8b94a3' },
}

export const PORT_COLOR: Record<PortKind, string> = {
  crude: CATEGORY_STYLE.tanker_crude.color,
  product: CATEGORY_STYLE.tanker_product.color,
  lng: CATEGORY_STYLE.gas_lng.color,
  lpg: CATEGORY_STYLE.gas_lpg.color,
  container: CATEGORY_STYLE.container.color,
  bulk: CATEGORY_STYLE.bulk.color,
}

/**
 * Silueta del casco vista desde arriba: proa hacia +x, eslora 1 (de -0.5 a 0.5), manga 0.34.
 * Se dibuja igual en el canvas del globo y en el SVG de la leyenda.
 */
export const HULL: readonly (readonly [number, number])[] = [
  [0.5, 0],
  [0.34, -0.12],
  [0.12, -0.17],
  [-0.46, -0.17],
  [-0.5, -0.13],
  [-0.5, 0.13],
  [-0.46, 0.17],
  [0.12, 0.17],
  [0.34, 0.12],
]

/** El casco como `points` de un SVG de `size` × `size`, apuntando a la derecha. */
export function hullPoints(size: number): string {
  return HULL.map(
    ([x, y]) => `${(size / 2 + x * size).toFixed(2)},${(size / 2 + y * size).toFixed(2)}`,
  ).join(' ')
}

/** Mezcla lineal de dos colores #rrggbb. */
export function mix(a: string, b: string, t: number): string {
  const pa = parseInt(a.slice(1), 16)
  const pb = parseInt(b.slice(1), 16)
  const ch = (p: number, s: number) => (p >> s) & 255
  const m = (s: number) => Math.round(ch(pa, s) * (1 - t) + ch(pb, s) * t)
  return `#${((1 << 24) | (m(16) << 16) | (m(8) << 8) | m(0)).toString(16).slice(1)}`
}

/** Aclara u oscurece un color #rrggbb por un factor de luz (0 a ~1.3). */
export function shade(c: string, k: number): string {
  const p = parseInt(c.slice(1), 16)
  const f = (s: number) => Math.max(0, Math.min(255, Math.round(((p >> s) & 255) * k)))
  return `#${((1 << 24) | (f(16) << 16) | (f(8) << 8) | f(0)).toString(16).slice(1)}`
}

export function vesselColor(v: AisVessel): string {
  return v.category ? CATEGORY_STYLE[v.category].color : UNCLASSIFIED.color
}

/** Proa si la hay; si no, rumbo sobre el fondo; si no, null (se dibuja un punto). */
export function vesselHeading(v: AisVessel): number | null {
  return v.heading ?? v.cog ?? null
}

/** Filtros de la leyenda: las categorías y «sin clasificar». */
export type Filter = Category | 'unclassified'
export const FILTERS: readonly Filter[] = [...CATEGORIES, 'unclassified']
export const styleOf = (f: Filter) => (f === 'unclassified' ? UNCLASSIFIED : CATEGORY_STYLE[f])
