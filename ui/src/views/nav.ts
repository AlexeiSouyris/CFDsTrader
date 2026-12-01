/** Las vistas de la app, en el orden de la navegación (por grupos, #992). */
import {
  BarChart3,
  BookOpen,
  ChartNoAxesCombined,
  ClipboardCheck,
  FlaskConical,
  FlaskRound,
  CandlestickChart,
  Droplets,
  FolderOpen,
  Fuel,
  Gauge,
  GraduationCap,
  History,
  Siren,
  Shuffle,
  House,
  LayoutDashboard,
  LayoutGrid,
  MonitorPlay,
  NotebookPen,
  ScrollText,
  Sigma,
  Trophy,
  Wallet,
} from 'lucide-react'

import type { ShellView } from '@/components/ui/app-shell'

export const VIEWS: ShellView[] = [
  {
    id: 'inicio',
    label: 'Inicio',
    short: 'Inicio',
    icon: House,
    description:
      'Elegí a dónde ir y mirá los resúmenes de la simulación. Resultados del pasado, no promesas.',
  },
  {
    id: 'panel',
    label: 'Panel',
    short: 'Panel',
    icon: LayoutDashboard,
    description: 'Cómo va el fondo, los índices, lo último de la simulación y la liquidez.',
  },
  {
    id: 'academia',
    label: 'Academia',
    short: 'Academia',
    icon: GraduationCap,
    description:
      'El curso por niveles, sus exámenes y qué herramienta abre cada lección. Lo califica el motor; todo en simulación.',
  },
  {
    id: 'replay',
    label: 'Replay',
    short: 'Replay',
    icon: History,
    description:
      'Práctica vela a vela con velas del pasado y la fecha oculta. El cursor vive en el motor: nunca se ve una vela futura.',
  },
  {
    id: 'crisis',
    label: 'Examen de crisis',
    short: 'Examen de crisis',
    icon: Siren,
    description:
      'Reviví un evento real con lo que se sabía en cada momento y repartí probabilidades. Se mide la calibración, no el resultado.',
  },
  {
    id: 'ysi',
    label: '¿Y si…?',
    short: '¿Y si…?',
    icon: Shuffle,
    description:
      'Elegí un shock y mirá cómo reaccionaron los mercados en episodios pasados, y qué les pasaría a tus posiciones paper. Casos históricos, no un pronóstico.',
  },
  {
    id: 'glosario',
    label: 'Glosario',
    short: 'Glosario',
    icon: BookOpen,
    description: 'Cada término técnico con su explicación y un ejemplo.',
  },
  {
    id: 'terminal',
    label: 'Terminal',
    short: 'Terminal',
    icon: CandlestickChart,
    description:
      'Mercados, gráfico, ticket, posiciones, órdenes y actividad. Solo simulación: no se envía ninguna orden real.',
  },
  {
    id: 'graficos',
    label: 'Gráficos',
    short: 'Gráficos',
    icon: BarChart3,
    description:
      'Un gráfico a pantalla completa con las velas del motor. Solo para mirar: sin órdenes.',
  },
  {
    id: 'multigrafico',
    label: 'Multigráfico',
    short: 'Multigráfico',
    icon: LayoutGrid,
    description:
      'Hasta cuatro gráficos a la vez, cada uno con su instrumento y timeframe. Solo para mirar: sin órdenes.',
  },
  {
    id: 'operaciones',
    label: 'Diario',
    short: 'Diario',
    icon: NotebookPen,
    description:
      'El diario de las operaciones en simulación: cada una con su motivo, el resultado del motor y la nota.',
  },
  {
    id: 'competencia',
    label: 'Trofeos',
    short: 'Trofeos',
    icon: Trophy,
    description:
      'Logros del proceso: respetar el stop, anotar cada operación y cumplir las reglas. Nunca premian la ganancia.',
  },
  {
    id: 'backtest',
    label: 'Backtest',
    short: 'Backtest',
    icon: ChartNoAxesCombined,
    description:
      'Las corridas de backtest del motor: cada una con sus costos, su detalle y sus estadísticas. Resultados del pasado, no promesas.',
  },
  {
    id: 'laboratorio',
    label: 'Laboratorio',
    short: 'Laboratorio',
    icon: FlaskRound,
    description:
      'Armá una estrategia con bloques y corrila sobre el pasado. Exploratorio, no vota: resultados del pasado en simulación, no promesas.',
  },
  {
    id: 'investigacion',
    label: 'Investigación',
    short: 'Investigación',
    icon: FlaskConical,
    description:
      'Corridas, modelo, propuestas, liquidez y glosario en un solo informe. Resultados del pasado, no promesas.',
  },
  {
    id: 'performance',
    label: 'Performance',
    short: 'Performance',
    icon: Gauge,
    description:
      'Resumen de la simulación: el fondo y sus estadísticas, paper vs backtest, aprendizaje y modelo. Resultados del pasado, no promesas.',
  },
  {
    id: 'propuestas',
    label: 'Propuestas',
    short: 'Propuestas',
    icon: ClipboardCheck,
    description: 'Las propuestas del motor que esperan al responsable.',
  },
  {
    id: 'liquidez',
    label: 'Liquidez',
    short: 'Liquidez',
    icon: Droplets,
    description:
      'Niveles de liquidez, FVG, sus estadísticas y el desequilibrio, como los manda el motor.',
  },
  {
    id: 'estudios',
    label: 'Estudios',
    short: 'Estudios',
    icon: Sigma,
    description:
      'Estacionalidad y otros estudios del pasado que calcula el motor. Descriptivos: no son pronósticos ni señales.',
  },
  {
    id: 'noticias',
    label: 'Noticias',
    short: 'Noticias',
    icon: FolderOpen,
    description:
      'Las noticias con su hora de publicación, las carpetas de cada miembro y el contexto de mercado.',
  },
  {
    id: 'energia',
    label: 'Energía',
    short: 'Energía',
    icon: Fuel,
    description:
      'Los inventarios y la producción semanales de la EIA y el globo de rutas de buques. Contexto, no señal.',
  },
  {
    id: 'sala',
    label: 'Sala de Situación',
    short: 'Sala de Situación',
    icon: MonitorPlay,
    description:
      'La vista de pared: globo, precios, relojes, pasos estrechos, noticias, VIX y alertas en mosaico, con el foco rotando. Contexto, no señales.',
  },
  {
    id: 'brief',
    label: 'Brief diario',
    short: 'Brief diario',
    icon: ScrollText,
    description:
      'El resumen de las 06:00 UTC escrito por el modelo local con los datos de la base, cada frase con su fuente. Describe; no recomienda.',
  },
  {
    id: 'fondo',
    label: 'Fondo',
    short: 'Fondo',
    icon: Wallet,
    description: 'El valor de la unidad y lo que tiene cada miembro.',
  },
]

/** La vista de inicio (sin hash). `#panel` sigue existiendo y abre el panel de siempre (#581). */
export const HOME_VIEW = 'inicio'

/** Una sección del menú y las vistas que viven adentro (por ejemplo Multigráfico en Gráficos). */
export type NavItem = { id: string; children: readonly string[] }
/** Un grupo del menú (#992): con título y plegable; el de Inicio va solo arriba, sin título. */
export type NavGroup = { id: string; title?: string; items: readonly NavItem[] }

/**
 * El menú por lo que hacés (#992, elegido por el dueño el 30-11-2026): Inicio solo arriba y cuatro
 * grupos con título. Es el mismo orden en la barra lateral, en «Más» del celular, en la paleta y en
 * la lista de atajos. Todas las vistas siguen con su hash de siempre.
 */
export const NAV_GROUPS: readonly NavGroup[] = [
  { id: 'inicio', items: [{ id: 'inicio', children: ['panel'] }] },
  {
    id: 'aprender',
    title: 'Aprender',
    items: [
      { id: 'academia', children: [] },
      { id: 'replay', children: [] },
      { id: 'crisis', children: [] },
      { id: 'ysi', children: [] },
      { id: 'glosario', children: [] },
    ],
  },
  {
    id: 'operar',
    title: 'Operar (simulación)',
    items: [
      { id: 'terminal', children: [] },
      { id: 'graficos', children: ['multigrafico'] },
      { id: 'operaciones', children: [] },
      { id: 'competencia', children: [] },
    ],
  },
  {
    id: 'analizar',
    title: 'Analizar',
    items: [
      { id: 'backtest', children: [] },
      { id: 'laboratorio', children: [] },
      { id: 'investigacion', children: ['performance', 'propuestas'] },
      { id: 'liquidez', children: [] },
      { id: 'estudios', children: [] },
    ],
  },
  {
    id: 'mercado',
    title: 'Mercado',
    items: [
      { id: 'noticias', children: [] },
      { id: 'energia', children: [] },
      { id: 'sala', children: [] },
      { id: 'brief', children: [] },
      { id: 'fondo', children: [] },
    ],
  },
]

/** Las secciones del menú, en orden (las vistas de adentro marcan la sección a la que pertenecen). */
export const NAV_SECTIONS: readonly string[] = NAV_GROUPS.flatMap((g) => g.items.map((i) => i.id))

/** La sección de cada vista que vive dentro de otra (los hashes de siempre siguen funcionando). */
const PARENT: Record<string, string> = Object.fromEntries(
  NAV_GROUPS.flatMap((g) => g.items.flatMap((i) => i.children.map((c) => [c, i.id]))),
)
export const sectionOf = (id: string) => PARENT[id] ?? id

/** El grupo del menú de una vista (o de su sección); `undefined` si no está en el menú. */
export const groupOf = (id: string) =>
  NAV_GROUPS.find((g) => g.items.some((i) => i.id === sectionOf(id)))?.id

/**
 * "Todas las vistas" (#618): cada sección del menú con las vistas que viven adentro. Lo abre "Más":
 * con la barra (lateral o la de abajo) cualquier vista queda a dos toques.
 */
export const MENU_GROUPS: readonly NavItem[] = NAV_GROUPS.flatMap((g) => g.items)

/**
 * Las pestañas principales (#286, #581), en orden: Inicio · Terminal · Gráficos · Investigación.
 * El gesto del trackpad pasa de una a la siguiente (desde una vista de adentro, como
 * `#performance`, cuenta la de su sección). Cada una tiene su hash y entra en el historial.
 */
export const MAIN_TABS = ['inicio', 'terminal', 'graficos', 'investigacion'] as const

/**
 * La barra de abajo del celular (#618): las cuatro pestañas principales y "Más". Entran sin
 * desplazarse en 320 px; el resto de las secciones y las vistas de adentro están en "Más".
 */
export const BAR_VIEWS = MAIN_TABS

/**
 * Atajos de función (#708), como en una terminal: F1 a F4 las pestañas principales y F6 a F10
 * otras secciones (F10, la Academia, #769). Las teclas no cambiaron con los grupos (#992); se listan
 * en el orden del menú. F5 queda libre (recarga la página en el navegador); F11 y F12 son del
 * navegador (pantalla completa y herramientas).
 */
export const FKEYS: Readonly<Record<string, string>> = Object.fromEntries(
  NAV_SECTIONS.flatMap((id) => {
    const key = (
      {
        inicio: 'F1',
        terminal: 'F2',
        graficos: 'F3',
        investigacion: 'F4',
        noticias: 'F6',
        fondo: 'F7',
        operaciones: 'F8',
        competencia: 'F9',
        academia: 'F10',
      } as Record<string, string>
    )[id]
    return key ? [[id, key]] : []
  }),
)
