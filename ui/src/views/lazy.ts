/**
 * Las vistas, cada una en su chunk (#886). `App` las importa de acá; los tests las precargan en
 * `src/test/setup.ts` para poder seguir dibujándolas de forma síncrona.
 */
import { lazyView } from '@/lib/lazy-view'

export const BacktestView = lazyView(() => import('@/views/backtest').then((m) => m.BacktestView))
export const PerformanceView = lazyView(() =>
  import('@/views/performance').then((m) => m.PerformanceView),
)
export const ResearchView = lazyView(() => import('@/views/research').then((m) => m.ResearchView))
export const LabView = lazyView(() => import('@/views/lab').then((m) => m.LabView))
export const HomeView = lazyView(() => import('@/views/home').then((m) => m.HomeView))
export const PanelView = lazyView(() => import('@/views/panel').then((m) => m.PanelView))
export const ProposalsView = lazyView(() => import('@/views/phase10').then((m) => m.ProposalsView))
export const FundView = lazyView(() => import('@/views/phase10').then((m) => m.FundView))
export const GlossaryView = lazyView(() => import('@/views/phase10').then((m) => m.GlossaryView))
export const TerminalView = lazyView(() => import('@/views/terminal').then((m) => m.TerminalView))
export const ChartsView = lazyView(() => import('@/views/index').then((m) => m.ChartsView))
export const MultichartView = lazyView(() =>
  import('@/views/multichart').then((m) => m.MultichartView),
)
export const LiquidityView = lazyView(() =>
  import('@/views/liquidity').then((m) => m.LiquidityView),
)
export const NewsView = lazyView(() => import('@/views/news').then((m) => m.NewsView))
export const StudiesView = lazyView(() => import('@/views/studies').then((m) => m.StudiesView))
export const EnergyView = lazyView(() => import('@/views/energy').then((m) => m.EnergyView))
export const JournalView = lazyView(() => import('@/views/journal').then((m) => m.JournalView))
export const CompetitionView = lazyView(() =>
  import('@/views/trophies').then((m) => m.CompetitionView),
)
export const AcademyView = lazyView(() => import('@/views/academy').then((m) => m.AcademyView))
export const ReplayView = lazyView(() => import('@/views/replay').then((m) => m.ReplayView))
export const CrisisView = lazyView(() => import('@/views/crisis').then((m) => m.CrisisView))
export const BriefView = lazyView(() => import('@/views/brief').then((m) => m.BriefView))
export const WhatIfView = lazyView(() => import('@/views/whatif').then((m) => m.WhatIfView))
export const SalaView = lazyView(() => import('@/views/sala').then((m) => m.SalaView))

/** Todas, para precargarlas cuando el navegador queda libre (y en los tests). */
const ALL_VIEWS = [
  HomeView,
  TerminalView,
  ChartsView,
  ResearchView,
  BacktestView,
  PerformanceView,
  LabView,
  PanelView,
  ProposalsView,
  FundView,
  GlossaryView,
  MultichartView,
  LiquidityView,
  NewsView,
  EnergyView,
  StudiesView,
  JournalView,
  CompetitionView,
  AcademyView,
  ReplayView,
  CrisisView,
  WhatIfView,
  BriefView,
  SalaView,
]

export const preloadAllViews = () => Promise.all(ALL_VIEWS.map((v) => v.preload())).then(() => {})
