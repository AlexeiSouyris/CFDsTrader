//! Programa 7 (#1013), puntos 12 y 13 autorizados por el dueño el 30-11-2026 («Sí, calculá filtro
//! y conteo»): **σ_h** del filtro de borde bruto y **conteo** de eventos y operaciones de H7.1,
//! H7.2 y H7.3 antes de congelar (`docs/analysis/2026-11-programa-7-niveles-flujo-preregistro.md`
//! §7 y §8). Sin P/L, sin retornos de la regla, sin resultados: de cada operación solo se mira la
//! apertura de `t + 1` (para saber si existe, §3.5) y su duración **máxima** (F6, sin precios
//! después de la entrada). El fuera de muestra no se carga. Estudio: no guarda nada en la base.
//!
//! ```text
//! DATABASE_URL=...?options=-c%20default_transaction_read_only%3Don \
//! cargo run --release -p cfds-backtest --example programa_7_conteo -- US500
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use cfds_backtest::research::stats::std_dev;
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_indicators::wilder_atr;
use cfds_liquidity::absorption::{
    AbsorptionConfig, AbsorptionLevel, AbsorptionSide, LevelOrigin, LevelRole, absorptions,
};
use cfds_liquidity::relative_volume;
use cfds_liquidity::session_flow::{
    Divergence, Exhaustion, SessionFlowConfig, SessionLevelKind as K, SessionLevels, session_flow,
    session_levels,
};
use cfds_market_data::{CandleSources, Catalog, ExchangeCalendar};
use cfds_patterns::{PatternsConfig, PivotKind, confirmed_pivots};
use cfds_storage::PgStore;
use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

macro_rules! cfg {
    ($f:literal) => {
        include_str!(concat!("../../../../config/", $f))
    };
}

/// Período de evaluación del pre-registro (§2): las 51 ventanas de validación concatenadas.
const EVAL_FROM: &str = "2013-02-01T00:00:00Z";
/// Inicio del fuera de muestra: no se carga ninguna vela desde acá.
const OOS_FROM: &str = "2025-11-01T00:00:00Z";
const SECOND_HALF_FROM: &str = "2021-01-01T00:00:00Z";
/// Reglas de §3.5 propuestas en el borrador (punto 5, todavía sin congelar).
const HOLD_BARS: usize = 8;
const LAST_ENTRY_MIN: i64 = 30;
const EXIT_BEFORE_CLOSE_MIN: i64 = 15;
const STOP_BUFFER_ATR: &str = "0.1";
const MAX_STOP_ATR: &str = "2";
/// F2 (días hábiles antes de un vencimiento) y F7 (sesiones y múltiplo), H7.3 (punto 9).
const ROLL_EXCLUSION_DAYS: usize = 5;
const SLOT_SESSIONS: usize = 20;
const SLOT_MIN_RV: &str = "2";
const MIN_TRADES: usize = 100;

/// Los seis niveles del programa (§3.2).
const SIX: [K; 6] = [K::OnHigh, K::OnLow, K::PdHigh, K::PdLow, K::PdVah, K::PdVal];

fn dec(s: &str) -> Decimal {
    s.parse().unwrap_or_default()
}

/// Un día con sesión: niveles, índices de la serie global y su ventana de cálculo.
struct Day {
    levels: SessionLevels,
    /// Índice global de la primera vela de la ventana `[apertura anterior, cierre)`.
    win_lo: usize,
    /// Uno más que la última vela de la ventana.
    win_hi: usize,
}

/// Un evento candidato, ya con la regla de operación evaluada hasta "existe o no".
#[derive(Clone)]
struct Event {
    t: usize,
    day: usize,
    key: String,
    long: bool,
    stop: Decimal,
}

#[derive(Default)]
struct Funnel {
    stages: Vec<(String, usize)>,
    trades_by_year: BTreeMap<i32, usize>,
    trades_by_half: [usize; 2],
    trades_by_side: [usize; 2],
}

fn in_session(c: &Candle, lv: &SessionLevels) -> bool {
    c.start >= lv.open && c.end() <= lv.close
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let id: InstrumentId = std::env::args()
        .nth(1)
        .ok_or("uso: programa_7_conteo US500|US100|US30")?
        .parse()?;
    let eval_from: DateTime<Utc> = EVAL_FROM.parse()?;
    let oos: DateTime<Utc> = OOS_FROM.parse()?;
    let half: DateTime<Utc> = SECOND_HALF_FROM.parse()?;
    let load_from: DateTime<Utc> = "2011-01-01T00:00:00Z".parse()?;

    let sources = CandleSources::from_toml(cfg!("candle_sources.toml"))?;
    let catalog = Catalog::from_toml(cfg!("instruments.toml"))?;
    let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    let calendar = ExchangeCalendar::load(&config_dir, catalog.exchange_map())?;
    let session = calendar.session_for(&id).ok_or("sin sesión")?.clone();
    let sf = SessionFlowConfig::from_toml(cfg!("session_flow.toml"))?;
    let tick = *sf.ticks.get(&id).ok_or("sin tick en session_flow.toml")?;
    let patterns =
        PatternsConfig::from_toml(cfg!("patterns.toml")).map_err(|e| format!("{e:?}"))?;
    let abs_cfg = AbsorptionConfig::from_toml(cfg!("liquidity.toml"))?;
    let store = PgStore::connect(&std::env::var("DATABASE_URL")?).await?;

    let rows = store
        .futures_candles_with_contract(&sources.futures_source, &id, Timeframe::M15, load_from, oos)
        .await?;
    if rows.last().is_some_and(|c| c.candle.start >= oos) {
        return Err("se cargó una vela del fuera de muestra".into());
    }
    let (bars, contracts): (Vec<Candle>, Vec<u64>) =
        rows.into_iter().map(|c| (c.candle, c.contract_id)).unzip();
    println!(
        "══ {id}: {} velas de 15m en [{load_from}, {oos})",
        bars.len()
    );
    let atr = wilder_atr(&bars, patterns.candles.atr_period);

    // ── Días con sesión y sus niveles ────────────────────────────────────────────────────────
    let first = bars.first().ok_or("sin velas")?.start.date_naive();
    let last = bars.last().ok_or("sin velas")?.start.date_naive();
    let mut days: Vec<Day> = Vec::new();
    let mut d: NaiveDate = first;
    while d <= last {
        if let Some(levels) = session_levels(&bars, &session, d, tick, &sf)
            && let Some((_, p_open, _)) = levels.prior
        {
            let win_lo = bars.partition_point(|c| c.start < p_open);
            let win_hi =
                bars.partition_point(|c| c.end() <= levels.close && c.start < levels.close);
            if win_hi > win_lo {
                days.push(Day {
                    levels,
                    win_lo,
                    win_hi,
                });
            }
        }
        d = d.succ_opt().ok_or("fecha")?;
    }

    // ── σ_h: cambio del cierre en 8 velas de la sesión (punto 13) ────────────────────────────
    let mut deltas: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut closes = Vec::new();
    for day in &days {
        let lv = &day.levels;
        if lv.open < eval_from || lv.close > oos {
            continue;
        }
        let s: Vec<usize> = (day.win_lo..day.win_hi)
            .filter(|&i| in_session(&bars[i], lv))
            .collect();
        for w in s.windows(HOLD_BARS + 1) {
            let (a, b) = (w[0], w[HOLD_BARS]);
            if b - a != HOLD_BARS || contracts[a] != contracts[b] {
                continue;
            }
            let x = (bars[b].close - bars[a].close).to_f64().unwrap_or(f64::NAN);
            deltas[0].push(x);
            deltas[if bars[a].start < half { 1 } else { 2 }].push(x);
            closes.push(bars[a].close);
        }
    }
    closes.sort();
    let sd = |v: &[f64]| std_dev(v).unwrap_or(f64::NAN);
    println!(
        "σ_h (8 velas, sesión, mismo contrato): {:.3} puntos (n = {}); 2013-02 → 2020: {:.3}; 2021 → 2025-10: {:.3}; mediana del cierre {}",
        sd(&deltas[0]),
        deltas[0].len(),
        sd(&deltas[1]),
        sd(&deltas[2]),
        closes.get(closes.len() / 2).copied().unwrap_or_default()
    );

    // ── Regla de operación común (§3.5): ¿existe la operación? ───────────────────────────────
    let buffer = dec(STOP_BUFFER_ATR);
    let max_stop = dec(MAX_STOP_ATR);
    let last_entry = TimeDelta::minutes(LAST_ENTRY_MIN);
    let exit_before = TimeDelta::minutes(EXIT_BEFORE_CLOSE_MIN);
    // Devuelve (fin de la ocupación, motivo del descarte).
    let trade_window = |e: &Event| -> Result<DateTime<Utc>, &'static str> {
        let lv = &days[e.day].levels;
        let entry = e.t + 1;
        let Some(eb) = bars.get(entry) else {
            return Err("F3");
        };
        if eb.start >= lv.close - last_entry || eb.start < lv.open {
            return Err("F4");
        }
        let exit_idx = (entry + HOLD_BARS - 1).min(days[e.day].win_hi - 1);
        let exit_at = bars[exit_idx].end().min(lv.close - exit_before);
        if exit_at > oos || bars.get(exit_idx).is_none_or(|b| b.end() > oos) {
            return Err("F3");
        }
        if contracts[days[e.day].win_lo] != contracts[exit_idx] {
            return Err("F1");
        }
        let Some(a) = atr[e.t].filter(|a| *a > Decimal::ZERO) else {
            return Err("ATR");
        };
        let dist = if e.long {
            eb.open - e.stop
        } else {
            e.stop - eb.open
        };
        if dist <= Decimal::ZERO || dist > max_stop * a {
            return Err("stop");
        }
        Ok(exit_at)
    };

    let report = |name: &str, raw: Vec<Event>, extra: &[(&str, usize)]| {
        let mut f = Funnel::default();
        f.stages.push(("eventos en la sesión".into(), raw.len()));
        let raw: Vec<Event> = raw
            .into_iter()
            .filter(|e| bars[e.t].start >= eval_from)
            .collect();
        f.stages
            .push(("F3 (señal desde 02-2013)".into(), raw.len()));
        for (n, v) in extra {
            f.stages.push(((*n).into(), *v));
        }
        let mut seen = BTreeSet::new();
        let raw: Vec<Event> = raw
            .into_iter()
            .filter(|e| seen.insert((e.day, e.key.clone())))
            .collect();
        f.stages
            .push(("F5 (primero por nivel o lado y sesión)".into(), raw.len()));
        let mut drop: BTreeMap<&str, usize> = BTreeMap::new();
        let mut busy_until: Option<DateTime<Utc>> = None;
        let mut ok = 0usize;
        let mut busy = 0usize;
        for e in &raw {
            match trade_window(e) {
                Err(why) => *drop.entry(why).or_default() += 1,
                Ok(exit_at) => {
                    if busy_until.is_some_and(|u| bars[e.t].end() < u) {
                        busy += 1;
                        continue;
                    }
                    busy_until = Some(exit_at);
                    ok += 1;
                    let st = bars[e.t].start;
                    *f.trades_by_year.entry(st.year()).or_default() += 1;
                    f.trades_by_half[usize::from(st >= half)] += 1;
                    f.trades_by_side[usize::from(!e.long)] += 1;
                }
            }
        }
        for (k, v) in &drop {
            f.stages.push((format!("descartados por {k}"), *v));
        }
        f.stages.push((
            "descartados por F6 (posición abierta, duración máxima)".into(),
            busy,
        ));
        println!("── {name}");
        for (s, n) in &f.stages {
            println!("   {s}: {n}");
        }
        println!(
            "   OPERACIONES: {ok} (2013-02 → 2020: {}; 2021 → 2025-10: {}; largos {}, cortos {}){}",
            f.trades_by_half[0],
            f.trades_by_half[1],
            f.trades_by_side[0],
            f.trades_by_side[1],
            if ok < MIN_TRADES {
                "  ⚠️ < 100"
            } else {
                ""
            }
        );
        println!("   por año: {:?}", f.trades_by_year);
    };

    // ── H7.1 y H7.2: flujo estimado del motor, día por día ──────────────────────────────────
    let mut h1: Vec<Event> = Vec::new();
    let mut h2: Vec<Event> = Vec::new();
    let strength = patterns.pivots.strength;
    for (di, day) in days.iter().enumerate() {
        let lv = &day.levels;
        let six: Vec<(K, Decimal)> = lv
            .levels
            .iter()
            .filter(|l| SIX.contains(&l.kind))
            .map(|l| (l.kind, l.price))
            .collect();
        let w = &bars[day.win_lo..day.win_hi];
        let flow = session_flow(w, &atr[day.win_lo..day.win_hi], lv, strength, &sf);
        let pivots = confirmed_pivots(w, strength);
        for (k, fb) in flow.iter().enumerate() {
            let t = day.win_lo + k;
            let c = &bars[t];
            if !in_session(c, lv) {
                continue;
            }
            let Some(a) = atr[t] else { continue };
            if let Some(side) = fb.exhaustion {
                let long = side == Exhaustion::Sellers;
                let best = six
                    .iter()
                    .filter(|(kind, p)| {
                        fb.touched.contains(kind)
                            && if long { c.close >= *p } else { c.close <= *p }
                    })
                    .min_by_key(|(_, p)| (c.close - *p).abs());
                if let Some((kind, p)) = best {
                    let stop = if long {
                        c.low.min(*p) - buffer * a
                    } else {
                        c.high.max(*p) + buffer * a
                    };
                    h1.push(Event {
                        t,
                        day: di,
                        key: format!("{kind:?}"),
                        long,
                        stop,
                    });
                }
            }
            if let Some(div) = fb.divergence {
                let want = match div {
                    Divergence::Bearish => PivotKind::High,
                    Divergence::Bullish => PivotKind::Low,
                };
                let Some(p2) = pivots
                    .iter()
                    .find(|p| p.confirmed_at == k && p.kind == want)
                else {
                    continue;
                };
                let p2_touch = flow[p2.index].touched.iter().any(|kind| SIX.contains(kind));
                if !p2_touch {
                    continue;
                }
                let long = div == Divergence::Bullish;
                let stop = if long {
                    p2.price - buffer * a
                } else {
                    p2.price + buffer * a
                };
                h2.push(Event {
                    t,
                    day: di,
                    key: format!("{div:?}"),
                    long,
                    stop,
                });
            }
        }
    }
    report("H7.1 nivel + agotamiento del delta estimado", h1, &[]);
    report(
        "H7.2 divergencia del delta estimado con P2 en un nivel",
        h2,
        &[],
    );

    // ── H7.3: absorción del motor en los seis niveles, con F2 y F7 ──────────────────────────
    // F2: los ROLL_EXCLUSION_DAYS días con sesión anteriores a cada cambio de contrato.
    let mut roll_week: BTreeSet<usize> = BTreeSet::new();
    for i in 1..bars.len() {
        if contracts[i] != contracts[i - 1] {
            let pos = days.partition_point(|d| d.levels.open <= bars[i].start);
            for j in pos.saturating_sub(ROLL_EXCLUSION_DAYS)..pos {
                roll_week.insert(j);
            }
        }
    }
    // F7: volumen de la misma franja de 15 m en las 20 sesiones anteriores.
    let slot = |t: usize, di: usize| -> Option<i64> {
        let m = (bars[t].start - days[di].levels.open).num_minutes();
        (m % 15 == 0).then_some(m / 15)
    };
    let mut slot_index: HashMap<(usize, i64), usize> = HashMap::new();
    for (di, day) in days.iter().enumerate() {
        for (t, c) in bars.iter().enumerate().take(day.win_hi).skip(day.win_lo) {
            if in_session(c, &day.levels)
                && let Some(s) = slot(t, di)
            {
                slot_index.insert((di, s), t);
            }
        }
    }
    let slot_rv = dec(SLOT_MIN_RV);
    let f7 = |t: usize, di: usize| -> bool {
        let (Some(s), Some(v)) = (slot(t, di), bars[t].volume) else {
            return false;
        };
        if di < SLOT_SESSIONS {
            return false;
        }
        let mut prev: Vec<Decimal> = Vec::with_capacity(SLOT_SESSIONS);
        for j in di - SLOT_SESSIONS..di {
            let Some(&u) = slot_index.get(&(j, s)) else {
                return false;
            };
            if contracts[u] != contracts[t] {
                return false;
            }
            let Some(vu) = bars[u].volume else {
                return false;
            };
            prev.push(vu);
        }
        prev.sort();
        let med = (prev[SLOT_SESSIONS / 2 - 1] + prev[SLOT_SESSIONS / 2]) / Decimal::TWO;
        med > Decimal::ZERO && v >= slot_rv * med
    };
    let mut h3: Vec<Event> = Vec::new();
    let mut cond = [0usize; 4];
    let (mut n_f2, mut n_f7, mut n_raw_period, mut n_both) = (0usize, 0usize, 0usize, 0usize);
    for (di, day) in days.iter().enumerate() {
        let lv = &day.levels;
        let lvls: Vec<AbsorptionLevel> = lv
            .levels
            .iter()
            .filter(|l| SIX.contains(&l.kind))
            .map(|l| AbsorptionLevel {
                origin: LevelOrigin::Session,
                kind: format!("{:?}", l.kind),
                role: match l.kind {
                    K::OnHigh | K::PdHigh => LevelRole::Resistance,
                    K::OnLow | K::PdLow => LevelRole::Support,
                    _ => LevelRole::Both,
                },
                price: l.price,
                from: l.exists_from,
                until: Some(lv.close),
            })
            .collect();
        let w = &bars[day.win_lo..day.win_hi];
        let found = absorptions(w, &lvls, None, &abs_cfg);
        // Descriptivo de las dos condiciones del detector (sin el nivel), velas de la sesión.
        let w_atr = wilder_atr(w, abs_cfg.atr_period.get());
        for (k, c) in w.iter().enumerate() {
            if !in_session(c, lv) || c.start < eval_from {
                continue;
            }
            let rv = relative_volume(w, k, abs_cfg.median_bars)
                .is_some_and(|r| r >= abs_cfg.min_relative_volume);
            let narrow = w_atr[k].is_some_and(|a| c.high - c.low <= abs_cfg.max_range_atr * a);
            cond[0] += 1;
            cond[1] += usize::from(rv);
            cond[2] += usize::from(narrow);
            cond[3] += usize::from(rv && narrow);
        }
        let mut per_bar: BTreeMap<usize, Vec<_>> = BTreeMap::new();
        for a in found {
            let t = day.win_lo + a.index;
            if in_session(&bars[t], lv) {
                per_bar.entry(t).or_default().push(a);
            }
        }
        for (t, list) in per_bar {
            if bars[t].start >= eval_from {
                n_raw_period += 1;
            }
            if list.len() > 1 {
                n_both += 1;
                continue;
            }
            let a = &list[0];
            let in_period = bars[t].start >= eval_from;
            if roll_week.contains(&di) {
                if in_period {
                    n_f2 += 1;
                }
                continue;
            }
            if !f7(t, di) {
                if in_period {
                    n_f7 += 1;
                }
                continue;
            }
            let Some(atr_t) = atr[t] else { continue };
            let long = a.side == AbsorptionSide::Support;
            let c = &bars[t];
            let Some(lvl) = a.levels.iter().min_by_key(|l| (c.close - l.price).abs()) else {
                continue;
            };
            let stop = if long {
                c.low.min(lvl.price) - buffer * atr_t
            } else {
                c.high.max(lvl.price) + buffer * atr_t
            };
            h3.push(Event {
                t,
                day: di,
                key: lvl.kind.clone(),
                long,
                stop,
            });
        }
    }
    println!(
        "   (H7.3) velas de la sesión en el período {}; volumen relativo ≥ 2: {}; rango ≤ 0,5 ATR: {}; las dos: {}",
        cond[0], cond[1], cond[2], cond[3]
    );
    report(
        "H7.3 absorción en un nivel (con F2 y F7)",
        h3,
        &[
            ("absorciones en el período (antes de F2 y F7)", n_raw_period),
            ("  sacadas por soporte y resistencia a la vez", n_both),
            ("  sacadas por F2 (semana del vencimiento)", n_f2),
            ("  sacadas por F7 (volumen de la misma franja)", n_f7),
        ],
    );
    Ok(())
}
