/**
 * Códigos de función de la paleta (⌘K o `/`, #1075), como en una terminal: `US100 GP` abre el
 * gráfico, `ECO` el calendario, `ORMUZ` el globo en el estrecho, `AYUDA GP` explica un código.
 * Este módulo es el único registro: qué códigos hay, qué hacen y cómo se leen. La paleta
 * (`app-shell.tsx`) ejecuta la acción. Solo navegación de la interfaz: no calcula nada.
 */

/** Lo que hace un código; la paleta lo lleva a cabo. */
export type CodeAction =
  | { kind: 'view'; view: string }
  | { kind: 'chart'; instrument: string }
  | { kind: 'calendar' }
  | { kind: 'sweep' }
  /** `match`: una palabra del nombre, en castellano o en inglés (como lo manda la fuente) */
  | { kind: 'chokepoint'; id: string; name: string; match: string }
  | { kind: 'cot'; instrument: string | null }
  | { kind: 'help'; code: string | null }

/** Qué toma el código: nada, un instrumento antes (`US100 GP`) o uno opcional después (`COT US100`). */
type Arg = 'none' | 'instrument' | 'optional-instrument' | 'optional-code'

export type FunctionCode = {
  code: string
  /** cómo se escribe */
  usage: string
  /** qué hace, corto */
  title: string
  /** la explicación de `AYUDA <código>` */
  help: string
  arg: Arg
  action: (arg: string | null) => CodeAction
}

/** Los pasos estrechos del globo (#1035): los ids de `/api/v1/ais/status`. */
const CHOKEPOINTS = {
  ORMUZ: { id: 'chokepoint6', name: 'Estrecho de Ormuz', match: 'ormuz|hormuz' },
  SUEZ: { id: 'chokepoint1', name: 'Canal de Suez', match: 'suez' },
  MALACA: { id: 'chokepoint5', name: 'Estrecho de Malaca', match: 'malaca|malacca' },
  BAB: { id: 'chokepoint4', name: 'Bab el-Mandeb', match: 'mandeb' },
} as const

const view = (id: string) => (): CodeAction => ({ kind: 'view', view: id })

export const FUNCTION_CODES: readonly FunctionCode[] = [
  {
    code: 'GP',
    usage: '<INSTRUMENTO> GP',
    title: 'Gráfico del instrumento',
    help: 'Abre Gráficos con ese instrumento, por ejemplo US100 GP. Solo para mirar: sin órdenes.',
    arg: 'instrument',
    action: (a) => ({ kind: 'chart', instrument: a ?? '' }),
  },
  {
    code: 'ECO',
    usage: 'ECO',
    title: 'Calendario económico',
    help: 'Abre Noticias en el calendario económico, con la hora de publicación de cada dato.',
    arg: 'none',
    action: () => ({ kind: 'calendar' }),
  },
  ...Object.entries(CHOKEPOINTS).map(([code, c]): FunctionCode => ({
    code,
    usage: code,
    title: `Globo en ${c.name}`,
    help: `Abre Energía con el globo de buques centrado en ${c.name}: su estado según el AIS y sus tránsitos. Contexto, no señal.`,
    arg: 'none',
    action: () => ({ kind: 'chokepoint', ...c }),
  })),
  {
    code: 'COT',
    usage: 'COT [INSTRUMENTO]',
    title: 'Contexto de mercado (COT)',
    help: 'Abre el contexto de mercado del Panel (posicionamiento COT, sentimiento y análogos), con el instrumento si se escribe: COT US100. Informativo, no es un pronóstico.',
    arg: 'optional-instrument',
    action: (a) => ({ kind: 'cot', instrument: a }),
  },
  {
    code: 'EST',
    usage: 'EST',
    title: 'Estudios',
    help: 'Abre Estudios: estacionalidad, estudio de eventos y correlaciones del pasado. Descriptivos, no señales.',
    arg: 'none',
    action: view('estudios'),
  },
  {
    code: 'CRISIS',
    usage: 'CRISIS',
    title: 'Examen de crisis',
    help: 'Abre el Examen de crisis: reviví un evento real y repartí probabilidades. Se mide la calibración.',
    arg: 'none',
    action: view('crisis'),
  },
  {
    code: 'YSI',
    usage: 'YSI',
    title: '¿Y si…?',
    help: 'Abre ¿Y si…?: un shock, cómo reaccionaron los mercados en episodios pasados y qué les pasaría a tus posiciones paper.',
    arg: 'none',
    action: view('ysi'),
  },
  {
    code: 'SALA',
    usage: 'SALA',
    title: 'Sala de Situación',
    help: 'Abre la Sala de Situación: la vista de pared con los paneles en mosaico.',
    arg: 'none',
    action: view('sala'),
  },
  {
    code: 'BT',
    usage: 'BT',
    title: 'Barrido de backtest',
    help: 'Abre Backtest en el barrido de variantes. Resultados del pasado, no promesas.',
    arg: 'none',
    action: () => ({ kind: 'sweep' }),
  },
  {
    code: 'AYUDA',
    usage: 'AYUDA [CÓDIGO]',
    title: 'Ayuda de los códigos',
    help: 'Lista los códigos o explica uno: AYUDA GP.',
    arg: 'optional-code',
    action: (a) => ({ kind: 'help', code: a }),
  },
]

const byCode = new Map(FUNCTION_CODES.map((c) => [c.code, c]))

/** Un código por su nombre (sin importar mayúsculas), o `undefined`. */
export const findCode = (code: string) => byCode.get(code.trim().toUpperCase())

export type CodeMatch = { code: FunctionCode; arg: string | null; action: CodeAction }

/**
 * Lee lo escrito en la paleta como un código, o `null` si no es uno. `instruments`: los del
 * catálogo; con la lista vacía (sin gateway) se acepta cualquier nombre de instrumento.
 */
export function parseCode(input: string, instruments: readonly string[]): CodeMatch | null {
  const words = input.trim().toUpperCase().split(/\s+/).filter(Boolean)
  if (words.length === 0 || words.length > 2) return null
  const known = (w: string) => {
    const hit = instruments.find((i) => i.toUpperCase() === w)
    if (hit) return hit
    return instruments.length === 0 && /^[A-Z0-9.]{2,12}$/.test(w) ? w : null
  }
  const make = (code: FunctionCode, arg: string | null): CodeMatch => ({
    code,
    arg,
    action: code.action(arg),
  })
  const [a, b] = words
  if (words.length === 1) {
    const c = byCode.get(a)
    return c && c.arg !== 'instrument' ? make(c, null) : null
  }
  // `US100 GP` (y también `GP US100`)
  const ca = byCode.get(a)
  const cb = byCode.get(b)
  if (cb?.arg === 'instrument' && !ca) {
    const i = known(a)
    return i ? make(cb, i) : null
  }
  if (!ca) return null
  if (ca.arg === 'instrument' || ca.arg === 'optional-instrument') {
    const i = known(b)
    return i ? make(ca, i) : null
  }
  if (ca.arg === 'optional-code') return byCode.has(b) ? make(ca, b) : null
  return null
}
