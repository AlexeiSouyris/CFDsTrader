//! Examen de replay «fade de la desviación VWAP» (#1089, lección 11.8): un día real de sesión de
//! los futuros (velas de 15 m, con volumen), sorteado con una semilla **solo dentro del período de
//! investigación** (el mismo sorteo que el examen de flujo). El estudiante avanza libre y, en la
//! vela del cursor, marca si el setup es válido (de qué lado) y dónde queda el objetivo VWAP. Al
//! terminar, el motor califica contra su propia definición.
//!
//! ```text
//! VWAP_t, σ_t     cfds_indicators::session_vwap con las velas 0..=t (config/vwap.toml), anclado
//!                 en la apertura de la sesión del día
//! toque en t      cfds_liquidity::session_flow con las velas 0..=t: t toca un nivel de sesión
//! setup corto t   toque en t y máximo_t ≥ VWAP_t + k·σ_t      (k = [replay] vwap_band_sigma)
//! setup largo t   toque en t y mínimo_t ≤ VWAP_t − k·σ_t
//! respuesta       en la vela del cursor: lado (short | long) y objetivo (precio)
//! acierto         t es setup de ese lado y |objetivo − VWAP_t| ≤ vwap_target_tolerance_atr × ATR_t
//! nota            aciertos ÷ (setups del motor hasta el cursor final + respuestas en velas que no
//!                 son setup); aprueba con vwap_setups_per_exam setups vistos como mínimo y la
//!                 nota >= quiz_pass_pct (el umbral de la Academia)
//! ```
//!
//! El nivel de sesión **reemplaza** al nivel de gamma, que no tenemos (lección 11.8). Los umbrales
//! del examen son PROVISORIOS, a confirmar por el dueño. Solo educativo: no es señal ni toca el
//! riesgo, el paper o las órdenes.

use cfds_backtest::research::program4::SplitMix64;
use cfds_core::{Candle, Timeframe};
use cfds_indicators::{SessionWindow, VwapConfig, VwapPoint, session_vwap, wilder_atr};
use cfds_liquidity::{FlowBar, SessionFlowConfig, SessionLevels, session_flow, session_levels};
use cfds_market_data::{Session, SplitConfig};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::flow_exam::FlowLevelView;
use crate::grade::pct;
use crate::replay::{BarStore, Draw, ReplayConfig, ReplayError, ReplayKind, ReplaySession};
use crate::session_flow::{DrawFail, SessionFlowDeps, draw_day};

/// Lo que el examen necesita para recalcular niveles, toques y VWAP con las velas visibles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VwapExam {
    pub session: Session,
    pub day: NaiveDate,
    pub tick: Decimal,
    pub cfg: SessionFlowConfig,
    pub vwap: VwapConfig,
    pub pivot_strength: usize,
    pub atr_period: usize,
    pub band_sigma: Decimal,
    pub target_tolerance_atr: Decimal,
}

/// De qué lado es el fade (`replay_vwap_answer.v1#/$defs/side`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeSide {
    /// Precio estirado arriba: se va en contra, hacia abajo.
    Short,
    /// Precio estirado abajo: hacia arriba.
    Long,
}

/// `replay_vwap_answer.v1#/$defs/request`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapAnswerRequest {
    pub side: FadeSide,
    pub target: Decimal,
}

/// `replay_vwap_answer.v1`: la marca en la vela `bar_index` (el cursor). No dice si acertó.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapAnswer {
    pub answer_id: u32,
    pub bar_index: usize,
    pub side: FadeSide,
    pub target: Decimal,
}

/// El VWAP de una vela visible (`None` en el calentamiento o fuera de la sesión).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapBarView {
    pub index: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub vwap: Option<Decimal>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub sd: Option<Decimal>,
    /// VWAP ± k·σ para cada k de `params.bands` (vacías sin valor).
    pub upper: Vec<Decimal>,
    pub lower: Vec<Decimal>,
}

/// Los parámetros con los que califica el motor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapParamsView {
    pub bands: Vec<Decimal>,
    pub band_sigma: Decimal,
    pub target_tolerance_atr: Decimal,
    pub touch_tolerance_atr: Decimal,
    pub atr_period: usize,
}

/// `replay_session.v1#/$defs/vwap`: lo que se ve del examen hasta el cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapExamView {
    pub params: VwapParamsView,
    /// Los niveles de sesión formados hasta el cierre de la vela del cursor.
    pub levels: Vec<FlowLevelView>,
    /// El VWAP de las velas pedidas (al abrir, todas las visibles; en un paso, las nuevas).
    pub bars: Vec<VwapBarView>,
}

/// Cómo quedó una vela del examen (`exam_result.v1#/$defs/vwap_item`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapItemGrade {
    pub bar_index: usize,
    /// Los lados que el motor marca como setup en esa vela (vacío: no era setup).
    pub setup: Vec<FadeSide>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub vwap: Option<Decimal>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub answer: Option<VwapAnswer>,
    pub side_ok: bool,
    pub target_ok: bool,
}

/// `exam_result.v1#/properties/vwap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VwapGrade {
    pub setups: usize,
    pub answered: usize,
    pub correct: usize,
    /// Respuestas en velas que el motor no marca como setup.
    pub false_marks: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub score_pct: Option<Decimal>,
    pub items: Vec<VwapItemGrade>,
}

/// Lo calculado con las velas `bars` (las visibles): función pura.
struct Snapshot {
    levels: SessionLevels,
    flow: Vec<FlowBar>,
    atr: Vec<Option<Decimal>>,
    vwap: Vec<Option<VwapPoint>>,
}

fn snapshot(exam: &VwapExam, bars: &[Candle]) -> Option<Snapshot> {
    let levels = session_levels(bars, &exam.session, exam.day, exam.tick, &exam.cfg)?;
    let atr = wilder_atr(bars, exam.atr_period);
    let flow = session_flow(bars, &atr, &levels, exam.pivot_strength, &exam.cfg);
    let window = SessionWindow {
        open: levels.open,
        close: levels.close,
    };
    let vwap = session_vwap(bars, &[window], &exam.vwap);
    Some(Snapshot {
        levels,
        flow,
        atr,
        vwap,
    })
}

impl Snapshot {
    /// Los lados del setup en la vela `t` según la definición del módulo.
    fn setup(&self, exam: &VwapExam, bars: &[Candle], t: usize) -> Vec<FadeSide> {
        let (Some(c), Some(Some(p)), Some(f)) = (bars.get(t), self.vwap.get(t), self.flow.get(t))
        else {
            return Vec::new();
        };
        if f.touched.is_empty() {
            return Vec::new();
        }
        let band = exam.band_sigma * p.sd;
        let mut out = Vec::new();
        if c.high >= p.vwap + band {
            out.push(FadeSide::Short);
        }
        if c.low <= p.vwap - band {
            out.push(FadeSide::Long);
        }
        out
    }
}

impl ReplaySession {
    /// Lo visible del examen VWAP, con el VWAP de las velas `from..=cursor`.
    pub(crate) fn vwap_view(&self, from: usize) -> Option<VwapExamView> {
        let exam = self.vwap.as_ref()?;
        let c = self.cursor();
        let bars = self.bars_until(c).ok()?;
        let s = snapshot(exam, bars)?;
        Some(VwapExamView {
            params: VwapParamsView {
                bands: exam.vwap.bands.clone(),
                band_sigma: exam.band_sigma,
                target_tolerance_atr: exam.target_tolerance_atr,
                touch_tolerance_atr: exam.cfg.touch_tolerance_atr,
                atr_period: exam.atr_period,
            },
            levels: s
                .levels
                .levels
                .iter()
                .map(|l| FlowLevelView {
                    kind: l.kind,
                    price: l.price,
                    from_index: bars.partition_point(|b| b.start < l.exists_from),
                })
                .collect(),
            bars: (from..=c)
                .map(|i| {
                    let p = s.vwap[i].as_ref();
                    VwapBarView {
                        index: i,
                        vwap: p.map(|p| p.vwap),
                        sd: p.map(|p| p.sd),
                        upper: p.map(|p| p.upper.clone()).unwrap_or_default(),
                        lower: p.map(|p| p.lower.clone()).unwrap_or_default(),
                    }
                })
                .collect(),
        })
    }

    /// Marca el setup en la vela del cursor. Solo en un examen VWAP abierto, en una vela del
    /// examen (no del calentamiento), una vez por vela y con un objetivo > 0.
    pub fn answer_vwap(&mut self, req: VwapAnswerRequest) -> Result<VwapAnswer, ReplayError> {
        if self.is_finished() {
            return Err(ReplayError::Finished);
        }
        if self.vwap.is_none() {
            return Err(ReplayError::Bad(
                "solo el examen VWAP lleva marcas de setup".into(),
            ));
        }
        let c = self.cursor();
        if c < self.warmup_bars || self.vwap_answers.iter().any(|a| a.bar_index == c) {
            return Err(ReplayError::Bad(
                "una marca por vela, en una vela del examen (no del calentamiento)".into(),
            ));
        }
        if req.target <= Decimal::ZERO {
            return Err(ReplayError::Bad("el objetivo tiene que ser > 0".into()));
        }
        let answer = VwapAnswer {
            answer_id: u32::try_from(self.vwap_answers.len() + 1).unwrap_or(u32::MAX),
            bar_index: c,
            side: req.side,
            target: req.target,
        };
        self.vwap_answers.push(answer);
        Ok(answer)
    }
}

/// Califica las marcas contra los setups del motor con las velas **hasta el cursor final** (lo
/// que se vio). Solo con la sesión terminada. Cada vela se juzga con las velas hasta ella (el
/// VWAP, el ATR y los toques son causales, así que da lo mismo que calcularlo una vez).
pub(crate) fn vwap_grade(s: &ReplaySession) -> Result<VwapGrade, ReplayError> {
    let bars = &s.all_bars()?[..=s.cursor()];
    let exam = s
        .vwap
        .as_ref()
        .ok_or_else(|| ReplayError::Bad("la sesión no es un examen VWAP".into()))?;
    let Some(snap) = snapshot(exam, bars) else {
        return Ok(VwapGrade {
            setups: 0,
            answered: s.vwap_answers.len(),
            correct: 0,
            false_marks: s.vwap_answers.len(),
            score_pct: None,
            items: Vec::new(),
        });
    };
    let mut items = Vec::new();
    for t in s.warmup_bars..bars.len() {
        let setup = snap.setup(exam, bars, t);
        let answer = s.vwap_answers.iter().find(|a| a.bar_index == t).copied();
        if setup.is_empty() && answer.is_none() {
            continue;
        }
        let vwap = snap.vwap[t].as_ref().map(|p| p.vwap);
        let side_ok = answer.is_some_and(|a| setup.contains(&a.side));
        let target_ok = match (answer, vwap, snap.atr[t]) {
            (Some(a), Some(v), Some(atr)) => {
                (a.target - v).abs() <= exam.target_tolerance_atr * atr
            }
            _ => false,
        };
        items.push(VwapItemGrade {
            bar_index: t,
            setup,
            vwap,
            answer,
            side_ok,
            target_ok,
        });
    }
    let setups = items.iter().filter(|i| !i.setup.is_empty()).count();
    let correct = items.iter().filter(|i| i.side_ok && i.target_ok).count();
    let false_marks = items
        .iter()
        .filter(|i| i.setup.is_empty() && i.answer.is_some())
        .count();
    Ok(VwapGrade {
        setups,
        answered: s.vwap_answers.len(),
        correct,
        false_marks,
        score_pct: pct(correct, setups + false_marks),
        items,
    })
}

/// Abre un examen VWAP: sortea con `seed` el instrumento (de `[replay] instruments`) y un día con
/// sesión del período de investigación con al menos `vwap_setups_per_exam` setups del motor en su
/// sesión (hasta `max_draws` días). El calentamiento es lo anterior a la apertura del día; el
/// examen, las velas de la sesión. Misma semilla y mismos datos, misma sesión.
#[allow(clippy::too_many_arguments)]
pub async fn open_vwap_session<S: BarStore>(
    store: &S,
    cfg: &ReplayConfig,
    split: &SplitConfig,
    deps: &SessionFlowDeps,
    vwap: &VwapConfig,
    lesson_id: Option<String>,
    seed: u64,
    id_salt: u64,
) -> Result<ReplaySession, ReplayError> {
    let mut rng = SplitMix64::new(seed);
    let id = cfg.instruments[rng.below(cfg.instruments.len())].clone();
    let (Some(session), Some(tick)) = (deps.sessions.get(&id), deps.cfg.ticks.get(&id)) else {
        return Err(ReplayError::NoData(id.to_string()));
    };
    let exam = VwapExam {
        session: session.clone(),
        day: NaiveDate::MIN,
        tick: *tick,
        cfg: deps.cfg.clone(),
        vwap: vwap.clone(),
        pivot_strength: deps.pivot_strength,
        atr_period: deps.atr_period,
        band_sigma: cfg.vwap_band_sigma,
        target_tolerance_atr: cfg.vwap_target_tolerance_atr,
    };
    let need = cfg.vwap_setups_per_exam;
    // Solo para elegir el día (no sale nada de esto): las velas de la sesión ya cerradas.
    let accept = |bars: &[Candle], levels: &SessionLevels| {
        let e = VwapExam {
            day: levels.day,
            ..exam.clone()
        };
        let Some(snap) = snapshot(&e, bars) else {
            return false;
        };
        let open = bars.partition_point(|c| c.start < levels.open);
        (open..bars.len())
            .filter(|t| !snap.setup(&e, bars, *t).is_empty())
            .count()
            >= need
    };
    let max = usize::try_from(cfg.max_draws).unwrap_or(usize::MAX);
    let drawn = match draw_day(store, split, &id, deps, &mut rng, max, accept).await {
        Ok(Some(d)) => d,
        Ok(None) => return Err(ReplayError::NoWindow(cfg.max_draws)),
        Err(DrawFail::NoData) => return Err(ReplayError::NoData(id.to_string())),
        Err(DrawFail::Store(e)) => return Err(ReplayError::Store(e)),
    };
    let warmup = drawn.bars.partition_point(|c| c.start < drawn.levels.open);
    let draw = Draw {
        instrument_id: id,
        timeframe: Timeframe::M15,
        research: drawn.research,
    };
    let sid = format!("rp-{:016x}", SplitMix64::new(seed ^ id_salt).next_u64());
    let mut s = ReplaySession::new(
        sid,
        ReplayKind::Vwap,
        lesson_id,
        seed,
        draw,
        drawn.bars,
        warmup,
    )?;
    s.vwap = Some(VwapExam {
        day: drawn.day,
        ..exam
    });
    Ok(s)
}
