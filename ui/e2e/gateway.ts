/**
 * El gateway simulado de las pruebas e2e (#661): cada `GET /api/v1/...` que pide la UI (y los `POST`
 * de la Academia, #770) se contesta desde `e2e/fixtures/` (o desde un ejemplo de `src/mocks/`), sin
 * red y sin gateway real.
 *
 * Cada ruta dice qué contrato de `contracts/` cumple su respuesta; `contracts.spec.ts` valida todas
 * las respuestas contra su esquema, así un fixture nunca inventa campos (CLAUDE.md §1).
 *
 * Una ruta que no está en la tabla se contesta con 501 y queda anotada: la prueba de humo falla y
 * dice cuál falta (hay que agregarla acá, con su contrato).
 */
import type { Page } from '@playwright/test'

import labCatalog from '../src/mocks/lab-catalog.json' with { type: 'json' }
import labReport from '../src/mocks/lab-report.json' with { type: 'json' }
import propsimTemplates from '../src/mocks/propsim-templates.json' with { type: 'json' }
import liquidityUs100 from '../src/mocks/liquidity-us100-15m.json' with { type: 'json' }
import academyCatalog from './fixtures/academy-catalog.json' with { type: 'json' }
import academyLessonDoc from './fixtures/academy-lesson-doc.json' with { type: 'json' }
import academyProgress from './fixtures/academy-progress.json' with { type: 'json' }
import analogs from './fixtures/analogs.json' with { type: 'json' }
import chokepointTension from './fixtures/chokepoint-tension.json' with { type: 'json' }
import compositeAlerts from './fixtures/composite-alerts.json' with { type: 'json' }
import darkFleet from './fixtures/dark-fleet.json' with { type: 'json' }
import analyticsCorrelation from './fixtures/analytics-correlation.json' with { type: 'json' }
import analyticsEventStudy from './fixtures/analytics-event-study.json' with { type: 'json' }
import aisStatus from './fixtures/ais-status.json' with { type: 'json' }
import aisTrack from './fixtures/ais-track.json' with { type: 'json' }
import aisVessels from './fixtures/ais-vessels.json' with { type: 'json' }
import analyticsSeasonality from './fixtures/analytics-seasonality.json' with { type: 'json' }
import crisisCatalog from './fixtures/crisis-catalog.json' with { type: 'json' }
import whatifReport from './fixtures/whatif-report.json' with { type: 'json' }
import dailyBrief from './fixtures/daily-brief.json' with { type: 'json' }
import backtestRuns from './fixtures/backtest-runs.json' with { type: 'json' }
import calendar from './fixtures/calendar.json' with { type: 'json' }
import emotions from './fixtures/emotions.json' with { type: 'json' }
import fundMovements from './fixtures/fund-movements.json' with { type: 'json' }
import fund from './fixtures/fund.json' with { type: 'json' }
import ibkrBarsMes from './fixtures/ibkr-bars-mes-15m.json' with { type: 'json' }
import ibkrBarsMnq from './fixtures/ibkr-bars-mnq-15m.json' with { type: 'json' }
import ibkrWatchlist from './fixtures/ibkr-watchlist.json' with { type: 'json' }
import instruments from './fixtures/instruments.json' with { type: 'json' }
import journal from './fixtures/journal.json' with { type: 'json' }
import journalNotes from './fixtures/journal-notes.json' with { type: 'json' }
import mlExperiments from './fixtures/ml-experiments.json' with { type: 'json' }
import news from './fixtures/news.json' with { type: 'json' }
import opsEvents from './fixtures/ops-events.json' with { type: 'json' }
import opsStatus from './fixtures/ops-status.json' with { type: 'json' }
import paperAccount from './fixtures/paper-account.json' with { type: 'json' }
import replay from './fixtures/replay.json' with { type: 'json' }
import sentiment from './fixtures/sentiment.json' with { type: 'json' }

/** La hora congelada de las pruebas: los fixtures están armados para este momento (UTC). */
export const NOW = '2026-11-25T16:00:00Z'

/** Una respuesta del gateway simulado y el contrato que cumple. */
export type MockRoute = {
  /** ruta sin query, por ejemplo `/api/v1/fund` */
  path: string
  /** `GET` si no se dice */
  method?: 'POST'
  /** archivo de `contracts/` que cumple la respuesta */
  schema: string
  /** `true` si la respuesta es una lista de mensajes de ese contrato */
  array?: boolean
  /** la respuesta (puede depender de la query o, en un `POST`, del pedido; sin pedido, uno típico) */
  body: (query: URLSearchParams, request?: unknown) => unknown
  /** `true` si es un flujo SSE: `body` es el único mensaje que se manda */
  sse?: boolean
}

/**
 * `liquidity_view.v1` de US100 desde el ejemplo de `src/mocks/` (sin su nota, que no es del
 * contrato). Los demás instrumentos van sin velas guardadas: la UI muestra "sin datos todavía".
 */
function liquidityView(query: URLSearchParams): unknown {
  const instrument = query.get('instrument') ?? 'US100'
  const timeframe = query.get('timeframe') ?? '15m'
  const source = { id: 'ig', label: 'IG CFD' }
  if (instrument === 'US100' && timeframe === '15m') {
    const view: Record<string, unknown> = {
      ...liquidityUs100,
      timeframe,
      source,
      generated_at: NOW,
    }
    delete view.note
    return view
  }
  return {
    instrument_id: instrument,
    timeframe,
    source,
    generated_at: NOW,
    as_of: null,
    candles: [],
    levels: [],
    fvgs: [],
    imbalance: [],
    stats: [],
  }
}

/**
 * `gateway_chart_events.v1` (#1034): la línea de tiempo de eventos del gráfico, vacía (sin
 * marcadores: los fixtures no inventan eventos). Repite instrumento, timeframe, fuente y rango.
 */
function chartEvents(query: URLSearchParams): unknown {
  const utc = (v: string | null, fallback: string) =>
    v ? new Date(v).toISOString().replace('.000Z', 'Z') : fallback
  return {
    instrument_id: query.get('instrument') ?? 'MNQ',
    timeframe: query.get('timeframe') ?? '15m',
    source: query.get('source') ?? 'ibkr',
    from: utc(query.get('from'), NOW),
    to: utc(query.get('to'), NOW),
    as_of: NOW,
    generated_at: NOW,
    move_bars: [1, 4],
    truncated: false,
    events: [],
  }
}

/** `gateway_ibkr_bars.v1`: velas de MNQ y MES en 15m; otro pedido, sin velas. */
function ibkrBars(query: URLSearchParams): unknown {
  const instrument = query.get('instrument') ?? 'MNQ'
  const timeframe = query.get('timeframe') ?? '15m'
  const fixture = { MNQ: ibkrBarsMnq, MES: ibkrBarsMes }[instrument]
  if (fixture && timeframe === '15m') return fixture
  return {
    instrument_id: instrument,
    timeframe,
    source: 'ibkr',
    as_of: NOW,
    generated_at: NOW,
    series: null,
    bars: [],
  }
}

/**
 * `ibkr_live_bar.v1`: un solo mensaje con la última vela ya cerrada de la historia (no cambia el
 * gráfico, así las capturas no dependen de la hora).
 */
function ibkrLive(query: URLSearchParams): unknown {
  const history = ibkrBars(query) as typeof ibkrBarsMnq
  const last = history.bars.at(-1)
  return {
    instrument_id: history.instrument_id,
    timeframe: history.timeframe,
    source: 'ibkr',
    status: last ? 'streaming' : 'waiting',
    reason: null,
    data_type: last ? 'delayed' : null,
    delay_seconds: last ? 600 : null,
    contract: history.series?.contract ?? null,
    forming: false,
    bar: last
      ? {
          start: last.start,
          end: new Date(Date.parse(last.start) + 15 * 60_000).toISOString().replace('.000Z', 'Z'),
          open: last.open,
          high: last.high,
          low: last.low,
          close: last.close,
          partial: false,
          ticks: 120,
        }
      : null,
    generated_at: NOW,
  }
}

/** El replay (#772): `fixtures/replay.json`; cada paso avanza un cursor que vuelve al abrir otra. */
const REPLAY_ID = replay.session.session_id
let replayCursor = replay.session.warmup_bars - 1

/**
 * lo que se pidió en la sesión abierta: el tipo, la lección (#826) y las entradas (para el
 * resultado, #790)
 */
let replaySaved = {
  kind: 'practice',
  lesson_id: null as string | null,
  marks: 0,
  orders: [] as Record<string, unknown>[],
}

function replaySession(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? { kind: 'practice' }) as {
    kind: string
    lesson_id?: string
    seed?: string
  }
  const lesson_id = req.lesson_id ?? null
  replayCursor = replay.session.warmup_bars - 1
  replaySaved = { kind: req.kind, lesson_id, marks: 0, orders: [] }
  const bars = replay.bars.slice(0, replayCursor + 1)
  return {
    ...replay.session,
    kind: req.kind,
    lesson_id,
    seed: req.seed ?? '42',
    cursor: replayCursor,
    bars,
  }
}

function replayStep(_query: URLSearchParams, request?: unknown): unknown {
  const from = replayCursor + 1
  const n = Math.min((request as { bars?: number } | undefined)?.bars ?? 1, 100)
  replayCursor = Math.min(replayCursor + n, replay.bars.length - 1)
  const done = replayCursor === replay.bars.length - 1
  return {
    session_id: REPLAY_ID,
    cursor: replayCursor,
    bars: replay.bars.slice(from, replayCursor + 1),
    done,
  }
}

/** `replay_mark.v1` y `replay_order.v1`: lo pedido, con su número y el cursor (#773, #791). */
function replayMark(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? { kind: 'level', price: '19900' }) as Record<string, unknown>
  const mark_id = (replaySaved.marks += 1)
  return {
    mark_id,
    kind: req.kind,
    price: req.price,
    bar_index: req.bar_index ?? null,
    cursor: replayCursor,
  }
}

function replayOrder(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? { side: 'long', risk_pct: '1', plan: '' }) as Record<string, unknown>
  const order_id = replaySaved.orders.length + 1
  const { side, risk_pct, plan } = req
  const order = {
    order_id,
    side,
    stop: req.stop ?? null,
    target: req.target ?? null,
    risk_pct,
    plan,
  }
  replaySaved.orders.push({ ...order, cursor: replayCursor })
  return { ...order, cursor: replayCursor }
}

/**
 * `exam_result.v1` de prueba (#790): las reglas salen de lo pedido (stop y plan) y el R es un
 * número fijo de prueba, no un cálculo. La fecha real: la del ejemplo de US100.
 */
function replayFinish(): unknown {
  const kind = replaySaved.kind
  const last = replay.bars.length - 1
  const rule = (rule: string, passed: boolean) => ({ rule, passed })
  const trades = replaySaved.orders.map((o) => {
    const stop = o.stop !== null
    const entry = Math.min(Number(o.cursor) + 1, last)
    const r = (v: string) => (stop ? v : null)
    return {
      order_id: o.order_id,
      rules: [rule('stop_present', stop), rule('plan_written', o.plan !== '')],
      outcome: {
        entry_index: entry,
        entry_price: replay.bars[entry].open,
        exit_index: last,
        exit_price: replay.bars[last].close,
        exit: 'end',
        r_gross: r('0.50'),
        costs_r: r('0.10'),
        r_net: r('0.40'),
      },
    }
  })
  const ok = trades.every((t) => t.rules.every((x) => x.passed))
  const levels =
    kind === 'levels'
      ? {
          marked: replaySaved.marks,
          engine: 2,
          matched_marks: 0,
          covered_levels: 0,
          precision_pct: replaySaved.marks ? '0' : null,
          coverage_pct: '0',
          tolerance: '2.5',
          engine_levels: ['19900.0', '19850.0'],
        }
      : null
  const candles = liquidityUs100.candles
  return {
    session_id: REPLAY_ID,
    kind,
    lesson_id: replaySaved.lesson_id,
    catalog_version: academyCatalog.catalog_version,
    passed: kind === 'practice' ? null : ok && kind !== 'levels',
    rules: kind === 'trades' ? [rule('enough_trades', trades.length >= 10)] : [],
    trades,
    levels,
    revealed: {
      instrument_id: 'US100',
      timeframe: '15m',
      source: 'futures',
      first_bar_at: candles[0].start,
      last_bar_at: candles[last].start,
    },
    graded_at: NOW,
  }
}

export const ROUTES: MockRoute[] = [
  {
    path: '/api/v1/instruments',
    schema: 'gateway_instruments.v1.schema.json',
    body: () => instruments,
  },
  { path: '/api/v1/liquidity', schema: 'liquidity_view.v1.schema.json', body: liquidityView },
  {
    path: '/api/v1/paper/account',
    schema: 'paper_account.v1.schema.json',
    body: () => paperAccount,
  },
  {
    path: '/api/v1/paper/positions',
    schema: 'position.v1.schema.json',
    array: true,
    body: () => [],
  },
  { path: '/api/v1/ops/status', schema: 'ops_status.v1.schema.json', body: () => opsStatus },
  {
    path: '/api/v1/ops/events',
    schema: 'ops_event.v1.schema.json',
    array: true,
    body: () => opsEvents,
  },
  {
    path: '/api/v1/ibkr/watchlist',
    schema: 'gateway_ibkr_watchlist.v1.schema.json',
    body: () => ibkrWatchlist,
  },
  { path: '/api/v1/ibkr/bars', schema: 'gateway_ibkr_bars.v1.schema.json', body: ibkrBars },
  // Eventos sobre el gráfico (#1034): sin eventos, con la forma del contrato
  {
    path: '/api/v1/chart/events',
    schema: 'gateway_chart_events.v1.schema.json',
    body: chartEvents,
  },
  {
    path: '/api/v1/ibkr/live',
    schema: 'ibkr_live_bar.v1.schema.json',
    sse: true,
    body: ibkrLive,
  },
  {
    path: '/api/v1/paper_comparisons',
    schema: 'paper_comparison.v1.schema.json',
    array: true,
    body: () => [],
  },
  // sin informe todavía: el gateway contesta `null`
  { path: '/api/v1/learning_report', schema: 'learning_report.v1.schema.json', body: () => null },
  {
    path: '/api/v1/learning_report/votes',
    schema: 'change_vote_status.v1.schema.json',
    array: true,
    body: () => [],
  },
  {
    path: '/api/v1/ml/experiments',
    schema: 'ml_experiment_entry.v1.schema.json',
    array: true,
    body: () => mlExperiments,
  },
  {
    path: '/api/v1/backtest_runs',
    schema: 'backtest_run.v1.schema.json',
    array: true,
    body: () => backtestRuns,
  },
  { path: '/api/v1/fund', schema: 'fund_summary.v1.schema.json', body: () => fund },
  {
    path: '/api/v1/fund/movements',
    schema: 'fund_movement.v1.schema.json',
    array: true,
    body: () => fundMovements,
  },
  { path: '/api/v1/calendar', schema: 'gateway_calendar.v1.schema.json', body: () => calendar },
  {
    path: '/api/v1/sentiment',
    schema: 'sentiment.v1.schema.json',
    array: true,
    body: () => sentiment,
  },
  {
    path: '/api/v1/analogs',
    schema: 'analog_report.v1.schema.json',
    array: true,
    body: () => analogs,
  },
  {
    path: '/api/v1/emotions',
    schema: 'emotional_state.v1.schema.json',
    array: true,
    body: () => emotions,
  },
  { path: '/api/v1/news', schema: 'gateway_news.v1.schema.json', body: () => news },
  // Energía (#882; vista propia desde #992): una serie de la EIA inventada, con la forma del
  // contrato (no son datos reales)
  {
    path: '/api/v1/energy',
    schema: 'gateway_energy.v1.schema.json',
    body: () => ({
      as_of: '2026-11-26T16:00:00Z',
      source: 'U.S. Energy Information Administration',
      series: [
        {
          series_id: 'PET.WCESTUS1.W',
          title: 'Weekly U.S. Ending Stocks excluding SPR of Crude Oil',
          report: 'wpsr',
          unit: 'thousand_barrels',
          points: [
            {
              period_end: '2026-11-13',
              value: '431165.5',
              vintage: 'revised',
              released_at: '2026-11-18T15:30:00Z',
              retrieved_at: '2026-11-18T15:32:00Z',
              change: null,
            },
            {
              period_end: '2026-11-20',
              value: '430000',
              vintage: 'first',
              released_at: '2026-11-25T15:30:00Z',
              retrieved_at: '2026-11-25T15:32:00Z',
              change: '-1165.5',
            },
          ],
        },
      ],
    }),
  },
  // Estudios (#1037): estacionalidad inventada con la forma del contrato (no son datos reales)
  {
    path: '/api/v1/analytics/seasonality',
    schema: 'gateway_seasonality.v1.schema.json',
    body: () => analyticsSeasonality,
  },
  // Examen de crisis (#1040) y ¿Y si…? (#1041): inventados con la forma del contrato
  {
    path: '/api/v1/academy/crisis',
    schema: 'crisis_exam_catalog.v1.schema.json',
    body: () => crisisCatalog,
  },
  { path: '/api/v1/whatif', schema: 'whatif_report.v1.schema.json', body: () => whatifReport },
  // Brief diario (#1123): texto y hechos inventados con la forma del contrato (no son datos reales)
  { path: '/api/v1/brief', schema: 'daily_brief.v1.schema.json', body: () => dailyBrief },
  // Estudio de evento (#1038): caminos inventados con la forma del contrato (no son datos reales)
  {
    path: '/api/v1/analytics/event-study',
    schema: 'gateway_event_study.v1.schema.json',
    body: () => analyticsEventStudy,
  },
  // Correlación móvil (#1039): valores inventados con la forma del contrato (no son datos reales)
  {
    path: '/api/v1/analytics/correlation',
    schema: 'gateway_correlation.v1.schema.json',
    body: () => analyticsCorrelation,
  },
  // Globo AIS (#1035): buques, estado de los pasos y un trayecto inventados con la forma de los
  // contratos (no son datos reales).
  {
    path: '/api/v1/ais/vessels',
    schema: 'gateway_ais_vessels.v1.schema.json',
    body: () => aisVessels,
  },
  {
    path: '/api/v1/ais/status',
    schema: 'gateway_ais_status.v1.schema.json',
    body: () => aisStatus,
  },
  {
    path: '/api/v1/ais/track',
    schema: 'gateway_ais_track.v1.schema.json',
    body: () => aisTrack,
  },
  // Buques tanque (ADR 0022 fase 2, #1016): posiciones inventadas con la forma del contrato.
  {
    path: '/api/v1/vessels',
    schema: 'gateway_vessels.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T20:00:00Z',
      window_minutes: 60,
      source: 'AISStream.io',
      vessels: [
        {
          mmsi: '538000001',
          name: 'TEST TANKER',
          ship_type: 80,
          chokepoint_id: 'chokepoint6',
          lat: 26.5,
          lon: 56.5,
          sog: 11.5,
          cog: 290,
          destination: 'FUJAIRAH',
          available_at: '2026-11-30T19:55:00Z',
        },
      ],
    }),
  },
  // GEX del SPX (#1086): sin foto, como mientras el ADR 0026 no esté aprobado.
  {
    path: '/api/v1/gex',
    schema: 'gateway_gex.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T20:00:00Z',
      max_age_hours: 96,
      assumption: 'Estimación. Supone que los dealers están comprados en calls y vendidos en puts.',
      snapshot: null,
      mapped: [],
    }),
  },
  // Grados-día de NOAA CPC (#1130): sin datos, como mientras el ADR 0027 no esté aprobado.
  {
    path: '/api/v1/degree-days',
    schema: 'gateway_degree_days.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T20:00:00Z',
      region: 'CONUS',
      normals_period: null,
      source: 'NOAA Climate Prediction Center (datos diarios preliminares)',
      note: 'Grados-día ponderados por población. Contexto, no una señal.',
      last_available_at: null,
      weeks: [],
      days: [],
    }),
  },
  // Mercados de predicción (#1130): sin fotos, como mientras el ADR 0028 no esté aprobado.
  {
    path: '/api/v1/prediction-markets',
    schema: 'gateway_prediction_markets.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T20:00:00Z',
      disclaimer: 'Informativo, no es asesoramiento. No son probabilidades «reales».',
      max_age_hours: 6,
      max_spread: '0.1',
      fed: null,
      treasury: [],
      events: [],
    }),
  },
  // Buques tanque con carga estimada (#1049): cifras inventadas con la forma del contrato.
  {
    path: '/api/v1/tankers',
    schema: 'gateway_tankers.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T20:00:00Z',
      computed_at: '2026-11-30T19:58:00Z',
      max_age_minutes: 180,
      source: 'AISStream.io; carga estimada por calado (adaptado de Tanker Tracker, MIT)',
      summary: {
        vessels: 1,
        laden: 1,
        partly_laden: 0,
        ballast: 0,
        unknown: 0,
        cargo_t: 250000,
        floating_storage: 0,
        sanctioned: 0,
      },
      vessels: [
        {
          mmsi: '538000001',
          imo: null,
          name: 'TEST TANKER',
          category: 'tanker_crude',
          lat: 26.5,
          lon: 56.5,
          zone_id: 'chokepoint6',
          position_at: '2026-11-30T19:55:00Z',
          load_state: 'laden',
          reason: null,
          warning: null,
          size_class: 'VLCC',
          load_fraction: 0.9,
          cargo_t: 250000,
          barrels_low: 1700000,
          barrels_high: 1900000,
          basis: 'class',
          stationary_since: null,
          floating_storage: false,
          sanction_list_at: null,
          sanction_name: null,
          sanction_programs: null,
        },
      ],
    }),
  },
  // Pasos estrechos (ADR 0022, #999): cifras inventadas con la forma del contrato (no son datos
  // reales). Ormuz con días y conteo; Bab el-Mandeb sin datos.
  {
    path: '/api/v1/chokepoints',
    schema: 'gateway_chokepoints.v1.schema.json',
    body: () => ({
      as_of: '2026-11-30T18:00:00Z',
      sources: {
        transits:
          'International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates',
        conflict: 'The GDELT Project',
      },
      chokepoints: [
        {
          chokepoint_id: 'chokepoint6',
          name: 'Estrecho de Ormuz',
          lon: 56.4,
          lat: 26.6,
          days: [
            {
              date: '2026-11-20',
              n_tanker: 41,
              n_total: 102,
              capacity_tanker: 3210000,
              available_at: '2026-11-25T15:00:00Z',
            },
          ],
          conflict: { computed_at: '2026-11-30T17:56:00Z', window_days: 7, n_events: 12 },
        },
        {
          chokepoint_id: 'chokepoint4',
          name: 'Bab el-Mandeb',
          lon: 43.4,
          lat: 12.6,
          days: [],
          conflict: null,
        },
      ],
    }),
  },
  // Flota oscura (#1120): un hueco inventado con la forma del contrato (no es un buque real).
  {
    path: '/api/v1/ais/dark-fleet',
    schema: 'gateway_dark_fleet.v1.schema.json',
    body: () => darkFleet,
  },
  // Alertas compuestas (#1121): reglas y un aviso inventados con la forma del contrato.
  {
    path: '/api/v1/alerts/composite',
    schema: 'gateway_composite_alerts.v1.schema.json',
    body: () => compositeAlerts,
  },
  // Índice de Tensión de Chokepoints (#1119): cifras inventadas con la forma del contrato.
  {
    path: '/api/v1/chokepoints/tension',
    schema: 'gateway_chokepoint_tension.v1.schema.json',
    body: () => chokepointTension,
  },
  { path: '/api/v1/journal', schema: 'gateway_journal.v1.schema.json', body: () => journal },
  // las notas del Diario (#923): una nota de ejemplo, no de una persona real
  {
    path: '/api/v1/journal/notes',
    schema: 'gateway_journal_notes.v1.schema.json',
    body: () => journalNotes,
  },
  // el ingreso (#960): antes del alta la API está abierta, así la app abre sin pantalla de ingreso
  {
    path: '/api/v1/auth/status',
    schema: 'auth_status.v1.schema.json',
    body: () => ({
      enrolled: false,
      required: false,
      signed_in: false,
      session_expires_at: null,
      login_available: true,
    }),
  },
  // alertas de TradingView (#944): una de ejemplo, solo informativa
  {
    path: '/api/v1/tradingview/alerts',
    schema: 'tradingview_alert.v1.schema.json',
    array: true,
    body: () => [
      {
        seq: 1,
        received_at: NOW,
        ticker: 'US100',
        exchange: 'CAPITALCOM',
        interval: '15',
        price: '21000.25',
        alert_time: NOW,
        message: 'Alerta de ejemplo de TradingView',
      },
    ],
  },
  // el barrido de variantes (#1028): los mercados y el período de investigación
  {
    path: '/api/v1/backtest/sweep/options',
    schema: 'backtest_sweep.v1.schema.json#/$defs/options',
    body: () => ({
      period_days: 730,
      max_markets: 4,
      default_markets: ['US500'],
      max_variants: 24,
      source_label: 'futuros CME/Eurex (base distinta al CFD)',
      instruments: [
        {
          instrument_id: 'US500',
          first_candle: '2011-01-02T23:00:00Z',
          holdout_start: '2025-11-01T00:00:00Z',
        },
      ],
    }),
  },
  // el laboratorio (#778): el catálogo que arma el motor con config/lab.toml y un informe real
  // (US500, EMA 20/50 en 1 h, 2020–2022, exploratorio)
  {
    path: '/api/v1/lab/catalog',
    schema: 'strategy_catalog.v1.schema.json',
    body: () => labCatalog,
  },
  {
    path: `/api/v1/lab/reports/${labReport.report_id}`,
    schema: 'lab_report.v1.schema.json',
    body: () => labReport,
  },
  // el último paso de un trabajo mientras corre (#854): la curva de la variante que acaba de
  // terminar, la que dibuja la vista en vivo (capital compuesto desde 1, reducido)
  {
    path: `/api/v1/lab/jobs/${'e'.repeat(64)}`,
    schema: 'lab_job_event.v1.schema.json',
    body: () => ({
      job_id: 'e'.repeat(64),
      seq: 12,
      state: 'running',
      stage: 'running_variants',
      percent: 35,
      variants_done: 3,
      variants_total: 6,
      report_ids: [],
      error: null,
      curve: { variant: 2, months: 4, equity: ['1', '1.012', '0.998', '1.021', '1.034'] },
      recorded_at: '2026-11-26T18:00:00Z',
    }),
  },
  // el simulador de cuenta fondeada (#807): las plantillas de config/propsim.toml (solo la genérica
  // en blanco)
  {
    path: '/api/v1/lab/propsim/templates',
    schema: 'prop_rules.v1.schema.json',
    array: true,
    body: () => propsimTemplates,
  },
  // la Academia (#769): el catálogo que sirve el motor para config/academy.toml (niveles 0–12, con las
  // preguntas y sin las claves, #837, #846 y #851) y el progreso de alguien que recién empieza (nada aprobado,
  // nada abierto a mano: todas las herramientas con candado)
  {
    path: '/api/v1/academy/catalog',
    schema: 'academy_catalog.v1.schema.json',
    body: () => academyCatalog,
  },
  {
    path: '/api/v1/academy/progress',
    schema: 'academy_progress.v1.schema.json',
    body: () => academyProgress,
  },
  // el texto de la lección que se abre primero (#799), una copia fija de docs/academia/: así un
  // cambio en el texto no cambia las capturas
  {
    path: `/api/v1/academy/lessons/${academyLessonDoc.lesson_id}/doc`,
    schema: 'academy_lesson_doc.v1.schema.json',
    body: () => academyLessonDoc,
  },
  {
    path: '/api/v1/academy/replay',
    method: 'POST',
    schema: 'replay_session.v1.schema.json',
    body: replaySession,
  },
  {
    path: `/api/v1/academy/replay/${REPLAY_ID}/step`,
    method: 'POST',
    schema: 'replay_step.v1.schema.json',
    body: replayStep,
  },
  {
    path: `/api/v1/academy/replay/${REPLAY_ID}/marks`,
    method: 'POST',
    schema: 'replay_mark.v1.schema.json',
    body: replayMark,
  },
  {
    path: `/api/v1/academy/replay/${REPLAY_ID}/finish`,
    method: 'POST',
    schema: 'exam_result.v1.schema.json',
    body: replayFinish,
  },
  {
    path: `/api/v1/academy/replay/${REPLAY_ID}/orders`,
    method: 'POST',
    schema: 'replay_order.v1.schema.json',
    body: replayOrder,
  },
  {
    path: '/api/v1/academy/widgets/position_pnl',
    method: 'POST',
    schema: 'academy_position_pnl.v1.schema.json',
    body: positionPnl,
  },
  {
    path: '/api/v1/academy/widgets/candle_spread',
    method: 'POST',
    schema: 'academy_candle_spread.v1.schema.json',
    body: candleSpread,
  },
  {
    path: '/api/v1/academy/widgets/news_fill',
    method: 'POST',
    schema: 'academy_news_fill.v1.schema.json',
    body: newsFill,
  },
  {
    path: '/api/v1/academy/events',
    method: 'POST',
    schema: 'academy_event.v1.schema.json',
    body: academyEvent,
  },
]

/**
 * `academy_position_pnl.v1` (#925): una respuesta de prueba con la forma del contrato. La cuenta de
 * verdad la hace el motor (`cfds_academy::widgets`, con sus tests); acá solo hay enteros de ejemplo.
 */
function positionPnl(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? { side: 'long', size: '2', entry: '6000', exit: '6025' }) as Record<
    string,
    string
  >
  const move = Number(req.exit) - Number(req.entry)
  const points = req.side === 'long' ? move : -move
  return { ...req, points: String(points), result: String(points * Number(req.size)) }
}

/** `academy_candle_spread.v1` (#925): una vela de ejemplo fija; el sorteo y las cuentas son del motor. */
function candleSpread(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? {}) as Record<string, string | null | undefined>
  const stop = req.stop_points ?? null
  return {
    instrument_id: req.instrument_id ?? 'US500',
    instruments: ['US500', 'US100', 'US30'],
    seed: req.seed ?? '42',
    timeframe: '15m',
    candle: {
      start: '2019-03-12T15:30:00Z',
      open: '2800.25',
      high: '2803.5',
      low: '2799',
      close: '2802',
    },
    spread_points: '0.9',
    range_points: '4.5',
    spread_pct_of_range: '20',
    stop_points: stop,
    spread_r: stop === null ? null : '0.23',
  }
}

/**
 * `academy_news_fill.v1` (#925): un día de ejemplo fijo con un CPI a las 12:30 UTC. El sorteo y
 * las ejecuciones de verdad son del motor (`cfds_academy::widgets::news_fill`, con sus tests).
 */
function newsFill(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? {}) as Record<string, string | null | undefined>
  const bars = Array.from({ length: 21 }, (_, k) => {
    const t = Date.parse('2017-03-15T10:30:00Z') + k * 900_000
    const o = 2350 + (k % 7)
    return {
      start: new Date(t).toISOString().replace('.000', ''),
      open: String(o),
      high: String(o + 3),
      low: String(o - 2),
      close: String(o + 1),
    }
  })
  const executions = bars.map((b, k) => {
    const next = bars[k + 1]
    if (!next) return null
    const moved = Number(next.open) - Number(b.close)
    return {
      decision_close: b.close,
      next_open: next.open,
      moved_points: String(moved),
      fill_long: `${next.open}.64`,
      fill_short: `${Number(next.open) - 1}.36`,
    }
  })
  return {
    instrument_id: req.instrument_id ?? 'US500',
    instruments: ['US500', 'US100', 'US30'],
    seed: req.seed ?? '7',
    timeframe: '15m',
    release: { series: 'cpi', published_at: '2017-03-15T12:30:00Z' },
    release_index: 8,
    bars,
    executions,
    spread_points: '0.9',
    adverse_points: '0.64',
  }
}

/** `academy_event.v1`: el evento como lo guardaría el motor (lección completada o desbloqueo a mano). */
function academyEvent(_query: URLSearchParams, request?: unknown): unknown {
  const req = (request ?? { kind: 'lesson_completed', lesson_id: '0.3' }) as Record<string, string>
  const override = req.kind === 'tool_override'
  return {
    seq: 1,
    member_id: academyProgress.member_id,
    kind: req.kind,
    lesson_id: override ? null : req.lesson_id,
    tool_id: override ? req.tool_id : null,
    action: override ? req.action : null,
    quiz: null,
    catalog_version: academyCatalog.catalog_version,
    recorded_at: NOW,
  }
}

/**
 * Intercepta todo `/api/**` de la página. Devuelve la lista de pedidos que no tienen respuesta
 * simulada (se contestan con 501).
 */
export async function mockGateway(page: Page): Promise<string[]> {
  const unmocked: string[] = []
  await page.route('**/api/**', async (route) => {
    const req = route.request()
    const url = new URL(req.url())
    const match = ROUTES.find(
      (r) => r.path === url.pathname && (r.method ?? 'GET') === req.method(),
    )
    if (!match) {
      unmocked.push(`${req.method()} ${url.pathname}${url.search}`)
      return route.fulfill({ status: 501, contentType: 'text/plain', body: 'sin fixture' })
    }
    const body = match.body(
      url.searchParams,
      req.method() === 'POST' ? (req.postDataJSON() as unknown) : undefined,
    )
    if (match.sse) {
      // un mensaje y se corta; `retry` largo para que el navegador no vuelva a pedir en la prueba
      return route.fulfill({
        contentType: 'text/event-stream',
        body: `retry: 600000\n\ndata: ${JSON.stringify(body)}\n\n`,
      })
    }
    return route.fulfill({ json: body })
  })
  return unmocked
}
