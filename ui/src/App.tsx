/**
 * Prototipo de la interfaz (#164, sigue al #30): carga → ingreso → armazón con las vistas.
 * Todo con datos de ejemplo: no se conecta al motor ni a IG y no calcula nada (CLAUDE.md §1).
 *
 * Cuatro pestañas principales (#286, #581): Inicio, Terminal, Gráficos e Investigación. Cada vista
 * tiene su hash y entra en el historial, así atrás/adelante del navegador cambia de pestaña. El
 * deslizamiento horizontal del trackpad y los atajos de teclado pasan a la pestaña anterior o
 * siguiente.
 */
import { lazy, Suspense, useCallback, useEffect, useState } from 'react'

import { LoadingScreen } from '@/components/ui/dot-loader'
import { CompositeAlertNotifier } from '@/components/ui/composite-alerts'
import { AppShell } from '@/components/ui/app-shell'
import { CopilotPanel } from '@/components/ui/copilot-panel'
import { NotFound } from '@/components/ui/not-found'
import { LoginIntroGate } from '@/components/ui/login-intro-gate'
import { SessionSettings } from '@/components/ui/session-settings'
import { SignIn } from '@/components/ui/sign-in'
import { ViewErrorBoundary } from '@/components/ui/view-error'
import { AUTH_REQUIRED_EVENT, fetchAuthStatus, type AuthStatus } from '@/lib/auth-api'
import { CURRENT_MEMBER, NOTICES } from '@/mocks'
import { introOnStart, introPreview, markIntroSeen } from '@/lib/intro-pref'
import { loginIntroWanted, preloadLoginIntro } from '@/lib/login-intro'
import { whenIdle } from '@/lib/lazy-view'
import { useTabSwipe } from '@/lib/use-tab-swipe'
import { BAR_VIEWS, FKEYS, HOME_VIEW, MAIN_TABS, NAV_GROUPS, sectionOf, VIEWS } from '@/views/nav'
import {
  AcademyView,
  BacktestView,
  ChartsView,
  CompetitionView,
  EnergyView,
  FundView,
  GlossaryView,
  HomeView,
  JournalView,
  LabView,
  LiquidityView,
  MultichartView,
  NewsView,
  PanelView,
  PerformanceView,
  preloadAllViews,
  ProposalsView,
  ReplayView,
  CrisisView,
  WhatIfView,
  BriefView,
  ResearchView,
  SalaView,
  StudiesView,
  TerminalView,
} from '@/views/lazy'

/** La intro (#581, etapa 9) se carga aparte: no pesa en las visitas siguientes. */
const Intro = lazy(() => import('@/components/ui/intro'))

const NOT_FOUND = 'no-encontrada'
const viewFromHash = () => {
  const id = typeof location === 'undefined' ? '' : location.hash.slice(1)
  if (!id) return HOME_VIEW
  return VIEWS.some((v) => v.id === id) ? id : NOT_FOUND
}

type Stage = 'loading' | 'signin' | 'app'
type Theme = 'dark' | 'light'

/**
 * Tema (#579): el que eligió la persona (guardado en este navegador) o, si nunca eligió, el del
 * sistema, y lo sigue si cambia. Sin `localStorage` (navegación privada) usa el del sistema.
 */
const THEME_KEY = 'cfds.theme'
const savedTheme = (): Theme | null => {
  try {
    const v = localStorage.getItem(THEME_KEY)
    return v === 'dark' || v === 'light' ? v : null
  } catch {
    return null
  }
}
const LIGHT_QUERY = '(prefers-color-scheme: light)'
const systemTheme = (): Theme =>
  typeof window !== 'undefined' && window.matchMedia?.(LIGHT_QUERY).matches ? 'light' : 'dark'

/** Hacia dónde entra la vista nueva: por el orden de la navegación (para la transición). */
const order = (id: string) => VIEWS.findIndex((v) => v.id === id)
const TABS = MAIN_TABS.map((id) => VIEWS.find((v) => v.id === id)!)
const byId = (id: string) => VIEWS.find((v) => v.id === id)!
const BAR = BAR_VIEWS.map(byId)
const GROUPS = NAV_GROUPS.map((g) => ({
  id: g.id,
  title: g.title,
  items: g.items.map((i) => ({ view: byId(i.id), children: i.children.map(byId) })),
}))
const navTo = (id: string) => (prev: { view: string; dir: number }) => ({
  view: id,
  dir: Math.sign(order(id) - order(prev.view)),
})

/**
 * El ingreso es real desde #960: lo decide el gateway (`GET /api/v1/auth/status`).
 * `infra/scripts/ui_liquidez.sh` saltea la pantalla con `VITE_SKIP_SIGNIN=1` para abrir directo en
 * la vista pedida (#231), solo en desarrollo; si el gateway pide sesión, la pantalla aparece igual.
 */
const FIRST_STAGE: Stage =
  import.meta.env.DEV && import.meta.env.VITE_SKIP_SIGNIN === '1' ? 'app' : 'loading'

/**
 * La intro de ingreso (#989, reemplaza al túnel de #414) sale en cada ingreso aceptado: no al
 * recargar ni al cambiar de vista, y tampoco cuando se saltea el ingreso (e2e). Para probarla igual
 * sin pasar por el ingreso, en desarrollo: `VITE_LOGIN_INTRO_PREVIEW=1`.
 */
const LOGIN_INTRO_ON_START = import.meta.env.DEV && import.meta.env.VITE_LOGIN_INTRO_PREVIEW === '1'

/** Sin sesión que haga falta (antes del alta, #960) o con sesión válida: directo a la app. */
const open = (s: AuthStatus | null | undefined) => !!s && (!s.required || s.signed_in)

export default function App({ initialStage = FIRST_STAGE }: { initialStage?: Stage }) {
  const [stage, setStage] = useState<Stage>(initialStage)
  const [loginIntro, setLoginIntro] = useState(
    () => LOGIN_INTRO_ON_START && initialStage === 'app' && loginIntroWanted(),
  )
  // El estado del ingreso (#960): `undefined` mientras se pide, `null` si el gateway no contestó.
  const [auth, setAuth] = useState<AuthStatus | null | undefined>(undefined)
  const [enrollOpen, setEnrollOpen] = useState(false)
  const refreshAuth = useCallback(async () => {
    try {
      const s = await fetchAuthStatus()
      setAuth(s)
      return s
    } catch {
      setAuth(null)
      return null
    }
  }, [])
  useEffect(() => {
    let alive = true
    fetchAuthStatus()
      .then((s) => {
        if (!alive) return
        setAuth(s)
        if (open(s)) setStage((st) => (st === 'signin' ? 'app' : st))
        else setStage((st) => (st === 'app' ? 'signin' : st))
      })
      .catch(() => {
        if (alive) setAuth(null)
      })
    const onRequired = () => {
      setStage('signin')
      void refreshAuth()
    }
    window.addEventListener(AUTH_REQUIRED_EVENT, onRequired)
    return () => {
      alive = false
      window.removeEventListener(AUTH_REQUIRED_EVENT, onRequired)
    }
  }, [refreshAuth])
  // la intro va antes del ingreso, solo la primera vez (y se puede volver a ver desde la paleta)
  const [intro, setIntro] = useState(
    () => (initialStage === 'loading' || introPreview()) && introOnStart(),
  )
  const endIntro = () => {
    markIntroSeen()
    setIntro(false)
    setStage((s) => (s === 'loading' ? (open(auth) ? 'app' : 'signin') : s))
  }
  const [{ view, dir }, setNav] = useState(() => ({ view: viewFromHash(), dir: 0 }))
  const [theme, setThemeState] = useState<Theme>(() => savedTheme() ?? systemTheme())
  const setTheme = (t: Theme) => {
    setThemeState(t)
    try {
      localStorage.setItem(THEME_KEY, t)
    } catch {
      // sin almacenamiento: vale para esta visita
    }
  }

  useEffect(() => {
    const mq = window.matchMedia?.(LIGHT_QUERY)
    if (!mq) return
    const onChange = (e: MediaQueryListEvent) => {
      if (!savedTheme()) setThemeState(e.matches ? 'light' : 'dark')
    }
    mq.addEventListener?.('change', onChange)
    return () => mq.removeEventListener?.('change', onChange)
  }, [])

  useEffect(() => {
    document.documentElement.dataset.theme = theme
    // barra del sistema en el celular (PWA, #307), del color del fondo de cada tema
    document
      .querySelector('meta[name="theme-color"]')
      ?.setAttribute('content', theme === 'dark' ? '#0a0b0d' : '#eef0f2')
  }, [theme])

  // El título de la pestaña dice la vista (#580): el historial y las pestañas se distinguen.
  useEffect(() => {
    const label =
      view === NOT_FOUND ? 'Página no encontrada' : VIEWS.find((v) => v.id === view)?.label
    document.title = label ? `${label} · CFDsTrader` : 'CFDsTrader'
  }, [view])

  useEffect(() => {
    if (stage !== 'loading' || intro) return
    const t = window.setTimeout(() => setStage(open(auth) ? 'app' : 'signin'), 900)
    return () => window.clearTimeout(t)
  }, [stage, intro, auth])

  // La intro de ingreso (#989) se baja mientras la persona completa el ingreso.
  useEffect(() => {
    if (stage !== 'signin') return
    return whenIdle(() => {
      preloadLoginIntro().catch(() => {
        // sin red: se vuelve a pedir al entrar (y si falla, se sigue sin intro)
      })
    })
  }, [stage])

  // Vistas en chunks aparte (#886): ya en la app, con el navegador libre, se bajan las demás para
  // que cambiar de pestaña sea inmediato.
  useEffect(() => {
    if (stage !== 'app') return
    return whenIdle(() => {
      preloadAllViews().catch(() => {
        // sin red: cada vista se vuelve a pedir al abrirla
      })
    })
  }, [stage])

  useEffect(() => {
    const onHash = () => setNav(navTo(viewFromHash()))
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])

  // la vista desde la que se entró a la Sala de Situación (#1076): Esc vuelve ahí
  const [beforeSala, setBeforeSala] = useState(HOME_VIEW)
  const select = (id: string) => {
    if (id === 'sala' && view !== 'sala') setBeforeSala(view === NOT_FOUND ? HOME_VIEW : view)
    if (location.hash !== `#${id}`) history.pushState(null, '', `#${id}`)
    setNav(navTo(id))
    window.scrollTo({ top: 0 })
  }

  // desde una vista de adentro (por ejemplo `#performance`) cuenta la pestaña de su sección
  const tab = (MAIN_TABS as readonly string[]).indexOf(sectionOf(view))
  useTabSwipe(
    (step) => {
      const next = MAIN_TABS[tab + step]
      if (next) select(next)
    },
    stage === 'app' && tab >= 0,
  )

  return (
    // Sin vidrio en ninguna parte (#708): superficies lisas; el fondo tenue lo pone el armazón (#1027).
    <div data-theme={theme} className="relative isolate min-h-svh bg-background text-foreground">
      <div className="relative z-10">
        {stage === 'loading' && !intro && <LoadingScreen />}
        {stage === 'signin' && (
          <SignIn
            key={enrollOpen ? 'enroll' : 'login'}
            enrolled={!enrollOpen && (auth?.enrolled ?? true)}
            loginAvailable={auth?.login_available ?? true}
            onSignIn={() => {
              setEnrollOpen(false)
              setStage('app')
              setLoginIntro(loginIntroWanted())
              void refreshAuth()
            }}
          />
        )}
        {stage === 'app' && <CompositeAlertNotifier />}
        {stage === 'app' && (
          <AppShell
            views={VIEWS}
            groups={GROUPS}
            bar={BAR}
            section={sectionOf(view)}
            home={HOME_VIEW}
            tabs={TABS}
            active={view}
            heading={
              view === NOT_FOUND
                ? {
                    label: 'Página no encontrada',
                    description: 'Esa dirección no existe en el prototipo.',
                  }
                : undefined
            }
            onSelect={select}
            onReplayIntro={() => setIntro(true)}
            theme={theme}
            onThemeChange={setTheme}
            fkeys={FKEYS}
            notices={NOTICES}
            user={CURRENT_MEMBER}
            session={
              <SessionSettings
                status={auth ?? null}
                onSignedOut={() => {
                  setStage('signin')
                  void refreshAuth()
                }}
                onEnroll={() => {
                  setEnrollOpen(true)
                  setStage('signin')
                }}
              />
            }
          >
            <ViewErrorBoundary key={view}>
              <Suspense fallback={<div aria-busy="true" className="min-h-[50vh]" />}>
                <div key={view} data-dir={dir} className="view-enter">
                  {view === 'backtest' && <BacktestView />}
                  {view === 'performance' && <PerformanceView onOpen={select} />}
                  {view === 'investigacion' && <ResearchView onOpen={select} />}
                  {view === 'laboratorio' && <LabView />}
                  {view === 'inicio' && <HomeView onOpen={select} />}
                  {view === 'panel' && <PanelView onOpen={select} />}
                  {view === 'propuestas' && <ProposalsView member={CURRENT_MEMBER} />}
                  {view === 'terminal' && <TerminalView member={CURRENT_MEMBER} />}
                  {view === 'graficos' && <ChartsView />}
                  {view === 'multigrafico' && <MultichartView />}
                  {view === 'liquidez' && <LiquidityView />}
                  {view === 'noticias' && <NewsView />}
                  {view === 'energia' && <EnergyView />}
                  {view === 'estudios' && <StudiesView />}
                  {view === 'operaciones' && <JournalView />}
                  {view === 'fondo' && <FundView />}
                  {view === 'competencia' && <CompetitionView />}
                  {view === 'academia' && <AcademyView />}
                  {view === 'replay' && <ReplayView />}
                  {view === 'crisis' && <CrisisView />}
                  {view === 'ysi' && <WhatIfView />}
                  {view === 'brief' && <BriefView />}
                  {view === 'sala' && <SalaView onExit={() => select(beforeSala)} />}
                  {view === 'glosario' && <GlossaryView />}
                  {view === NOT_FOUND && <NotFound onHome={() => select(HOME_VIEW)} />}
                </div>
              </Suspense>
            </ViewErrorBoundary>
            {view !== 'sala' && <CopilotPanel view={view} />}
          </AppShell>
        )}
      </div>
      {loginIntro && <LoginIntroGate onDone={() => setLoginIntro(false)} />}
      {intro && (
        <Suspense fallback={<div className="fixed inset-0 z-[100] bg-[#0a0a0b]" />}>
          <Intro onDone={endIntro} />
        </Suspense>
      )}
    </div>
  )
}
