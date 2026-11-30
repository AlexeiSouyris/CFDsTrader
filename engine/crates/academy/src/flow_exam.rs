//! Examen de replay «nivel = dónde, flujo = qué» (#981, lección 11.7): un día real de sesión de
//! los futuros (velas de 15 m), sorteado con una semilla **solo dentro del período de
//! investigación** (el mismo sorteo que el interactivo de las lecciones 11.5 a 11.7). El cursor
//! se para en cada vela que **el motor** marca como toque de un nivel de sesión; ahí el estudiante
//! elige el nivel tocado y juzga agotamiento y divergencia del flujo estimado, y no puede avanzar
//! sin contestar. Al terminar, el motor califica contra sus propias marcas.
//!
//! ```text
//! toque en t        cfds_liquidity::session_flow con las velas 0..=t (nada posterior al cursor)
//! respuesta         nivel (uno de los que ya existían al empezar t), agotamiento
//!                   (sellers | buyers | none) y divergencia (bearish | bullish | none)
//! acierto           el nivel está entre los que tocó t, y agotamiento y divergencia son los del
//!                   motor en t; las tres cosas
//! nota              aciertos ÷ toques del motor hasta el cursor final (un toque sin respuesta
//!                   no acierta); aprueba con flow_touches_per_exam toques como mínimo y la nota
//!                   >= quiz_pass_pct (el umbral de la Academia)
//! ```
//!
//! Los parámetros de toque, agotamiento y divergencia son los de `config/session_flow.toml`
//! (aprobados por el dueño); acá no se cambia ninguno. Solo educativo: no es señal ni toca el
//! riesgo, el paper o las órdenes.

use cfds_backtest::research::program4::SplitMix64;
use cfds_core::{Candle, Timeframe};
use cfds_indicators::wilder_atr;
use cfds_liquidity::{
    Divergence, Exhaustion, FlowBar, SessionFlowConfig, SessionLevelKind, SessionLevels,
    session_flow, session_levels,
};
use cfds_market_data::{Session, SplitConfig};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::grade::pct;
use crate::replay::{BarStore, Draw, ReplayConfig, ReplayError, ReplayKind, ReplaySession};
use crate::session_flow::{DrawFail, SessionFlowDeps, draw_day};

/// Lo que el examen de flujo necesita para recalcular niveles y flujo con las velas visibles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowExam {
    pub session: Session,
    pub day: NaiveDate,
    pub tick: Decimal,
    pub cfg: SessionFlowConfig,
    pub pivot_strength: usize,
    pub atr_period: usize,
}

/// Qué lado se agota, o ninguno (`replay_flow_answer.v1#/$defs/exhaustion`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExhaustionRead {
    Sellers,
    Buyers,
    None,
}

impl From<Option<Exhaustion>> for ExhaustionRead {
    fn from(e: Option<Exhaustion>) -> Self {
        match e {
            Some(Exhaustion::Sellers) => Self::Sellers,
            Some(Exhaustion::Buyers) => Self::Buyers,
            None => Self::None,
        }
    }
}

/// Qué divergencia se confirmó, o ninguna (`replay_flow_answer.v1#/$defs/divergence`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivergenceRead {
    Bearish,
    Bullish,
    None,
}

impl From<Option<Divergence>> for DivergenceRead {
    fn from(d: Option<Divergence>) -> Self {
        match d {
            Some(Divergence::Bearish) => Self::Bearish,
            Some(Divergence::Bullish) => Self::Bullish,
            None => Self::None,
        }
    }
}

/// `replay_flow_answer.v1#/$defs/request`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowAnswerRequest {
    pub level: SessionLevelKind,
    pub exhaustion: ExhaustionRead,
    pub divergence: DivergenceRead,
}

/// `replay_flow_answer.v1`: la respuesta en el toque de la vela `bar_index` (el cursor de ese
/// momento). No dice si acertó: eso sale al terminar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowAnswer {
    pub answer_id: u32,
    pub bar_index: usize,
    pub level: SessionLevelKind,
    pub exhaustion: ExhaustionRead,
    pub divergence: DivergenceRead,
}

/// Un nivel de sesión que ya existe, con la primera vela que lo puede tocar (sin fecha real).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowLevelView {
    pub kind: SessionLevelKind,
    pub price: Decimal,
    /// La primera vela que empezó con el nivel ya formado.
    pub from_index: usize,
}

/// El flujo estimado de una vela visible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowBarView {
    pub index: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub est_delta: Option<Decimal>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub cum_delta: Option<Decimal>,
}

/// Los parámetros de `config/session_flow.toml` con los que califica el motor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowParamsView {
    pub touch_tolerance_atr: Decimal,
    pub exhaustion_bars: usize,
    pub pivot_strength: usize,
    pub atr_period: usize,
}

/// `replay_session.v1#/$defs/flow`: lo que se ve del examen de flujo hasta el cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowView {
    pub params: FlowParamsView,
    /// Todos los niveles formados hasta el cierre de la vela del cursor.
    pub levels: Vec<FlowLevelView>,
    /// El flujo de las velas pedidas (al abrir, todas las visibles; en un paso, las nuevas).
    pub bars: Vec<FlowBarView>,
    /// La vela del cursor si el motor la marca como toque y todavía no tiene respuesta.
    #[serde(deserialize_with = "Option::deserialize")]
    pub pending_touch: Option<usize>,
}

/// Cómo quedó un toque del motor (`exam_result.v1#/$defs/flow_touch`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowTouchGrade {
    pub bar_index: usize,
    /// Los niveles que tocó la vela, según el motor.
    pub touched: Vec<SessionLevelKind>,
    pub exhaustion: ExhaustionRead,
    pub divergence: DivergenceRead,
    #[serde(deserialize_with = "Option::deserialize")]
    pub answer: Option<FlowAnswer>,
    pub level_ok: bool,
    pub exhaustion_ok: bool,
    pub divergence_ok: bool,
}

/// `exam_result.v1#/properties/flow`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowGrade {
    pub touches: usize,
    pub answered: usize,
    pub correct: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub score_pct: Option<Decimal>,
    pub items: Vec<FlowTouchGrade>,
}

/// Niveles y flujo con las velas `bars` (las visibles): función pura.
fn snapshot(exam: &FlowExam, bars: &[Candle]) -> Option<(SessionLevels, Vec<FlowBar>)> {
    let levels = session_levels(bars, &exam.session, exam.day, exam.tick, &exam.cfg)?;
    let atr = wilder_atr(bars, exam.atr_period);
    let flow = session_flow(bars, &atr, &levels, exam.pivot_strength, &exam.cfg);
    Some((levels, flow))
}

/// Los toques del motor en `flow` desde `from`.
fn touches_from(flow: &[FlowBar], from: usize) -> usize {
    flow.iter()
        .skip(from)
        .filter(|b| !b.touched.is_empty())
        .count()
}

impl ReplaySession {
    /// Si el motor marca un toque en la vela `i`, con las velas `0..=i` (ni una más).
    pub(crate) fn touch_at(&self, i: usize) -> bool {
        let Some(exam) = &self.flow else {
            return false;
        };
        let Some(bars) = self.bars.get(..=i) else {
            return false;
        };
        snapshot(exam, bars).is_some_and(|(_, f)| f.get(i).is_some_and(|b| !b.touched.is_empty()))
    }

    /// La vela del cursor si es un toque sin respuesta (examen de flujo abierto).
    pub fn pending_touch(&self) -> Option<usize> {
        let c = self.cursor();
        let answered = self.flow_answers.iter().any(|a| a.bar_index == c);
        (self.flow.is_some() && !self.is_finished() && !answered && self.touch_at(c)).then_some(c)
    }

    /// Lo visible del examen de flujo, con el flujo de las velas `from..=cursor`.
    pub(crate) fn flow_view(&self, from: usize) -> Option<FlowView> {
        let exam = self.flow.as_ref()?;
        let c = self.cursor();
        let bars = self.bars_until(c).ok()?;
        let (levels, flow) = snapshot(exam, bars)?;
        Some(FlowView {
            params: FlowParamsView {
                touch_tolerance_atr: exam.cfg.touch_tolerance_atr,
                exhaustion_bars: exam.cfg.exhaustion_bars,
                pivot_strength: exam.pivot_strength,
                atr_period: exam.atr_period,
            },
            levels: levels
                .levels
                .iter()
                .map(|l| FlowLevelView {
                    kind: l.kind,
                    price: l.price,
                    from_index: bars.partition_point(|b| b.start < l.exists_from),
                })
                .collect(),
            bars: (from..=c)
                .map(|i| FlowBarView {
                    index: i,
                    est_delta: flow[i].est_delta,
                    cum_delta: flow[i].cum_delta,
                })
                .collect(),
            pending_touch: self.pending_touch(),
        })
    }

    /// Contesta el toque de la vela del cursor. Solo en un examen de flujo abierto, en una vela que
    /// el motor marca como toque, una vez, y con un nivel que ya existía al empezar la vela.
    pub fn answer_flow(&mut self, req: FlowAnswerRequest) -> Result<FlowAnswer, ReplayError> {
        if self.is_finished() {
            return Err(ReplayError::Finished);
        }
        let Some(exam) = &self.flow else {
            return Err(ReplayError::Bad(
                "solo el examen de flujo se contesta en los toques".into(),
            ));
        };
        let Some(c) = self.pending_touch() else {
            return Err(ReplayError::Bad(
                "la vela del cursor no es un toque del motor o ya tiene respuesta".into(),
            ));
        };
        let bars = self.bars_until(c)?;
        let start = bars[c].start;
        let exists = snapshot(exam, bars).is_some_and(|(levels, _)| {
            levels
                .levels
                .iter()
                .any(|l| l.kind == req.level && l.exists_from <= start)
        });
        if !exists {
            return Err(ReplayError::Bad(
                "ese nivel no existía al empezar la vela del cursor".into(),
            ));
        }
        let answer = FlowAnswer {
            answer_id: u32::try_from(self.flow_answers.len() + 1).unwrap_or(u32::MAX),
            bar_index: c,
            level: req.level,
            exhaustion: req.exhaustion,
            divergence: req.divergence,
        };
        self.flow_answers.push(answer);
        Ok(answer)
    }
}

/// Califica las respuestas contra los toques del motor con las velas **hasta el cursor final**
/// (lo que se vio). Solo con la sesión terminada.
pub(crate) fn flow_grade(s: &ReplaySession) -> Result<FlowGrade, ReplayError> {
    let bars = &s.all_bars()?[..=s.cursor()];
    let exam = s
        .flow
        .as_ref()
        .ok_or_else(|| ReplayError::Bad("la sesión no es un examen de flujo".into()))?;
    let flow = snapshot(exam, bars).map(|(_, f)| f).unwrap_or_default();
    let items: Vec<FlowTouchGrade> = flow
        .iter()
        .enumerate()
        .skip(s.warmup_bars)
        .filter(|(_, b)| !b.touched.is_empty())
        .map(|(i, b)| {
            let answer = s.flow_answers.iter().find(|a| a.bar_index == i).copied();
            let exhaustion = ExhaustionRead::from(b.exhaustion);
            let divergence = DivergenceRead::from(b.divergence);
            FlowTouchGrade {
                bar_index: i,
                touched: b.touched.clone(),
                exhaustion,
                divergence,
                level_ok: answer.is_some_and(|a| b.touched.contains(&a.level)),
                exhaustion_ok: answer.is_some_and(|a| a.exhaustion == exhaustion),
                divergence_ok: answer.is_some_and(|a| a.divergence == divergence),
                answer,
            }
        })
        .collect();
    let correct = items
        .iter()
        .filter(|g| g.level_ok && g.exhaustion_ok && g.divergence_ok)
        .count();
    Ok(FlowGrade {
        touches: items.len(),
        answered: items.iter().filter(|g| g.answer.is_some()).count(),
        correct,
        score_pct: pct(correct, items.len()),
        items,
    })
}

/// Abre un examen de flujo: sortea con `seed` el instrumento (de `[replay] instruments`) y un día
/// con sesión del período de investigación con al menos `flow_touches_per_exam` toques del motor
/// en su sesión (hasta `max_draws` días). El calentamiento es lo anterior a la apertura del día
/// (la sesión anterior y la noche); el examen, las velas de la sesión. Misma semilla y mismos
/// datos, misma sesión.
#[allow(clippy::too_many_arguments)]
pub async fn open_flow_session<S: BarStore>(
    store: &S,
    cfg: &ReplayConfig,
    split: &SplitConfig,
    deps: &SessionFlowDeps,
    lesson_id: Option<String>,
    seed: u64,
    id_salt: u64,
) -> Result<ReplaySession, ReplayError> {
    let mut rng = SplitMix64::new(seed);
    let id = cfg.instruments[rng.below(cfg.instruments.len())].clone();
    let need = cfg.flow_touches_per_exam;
    let (pivot_strength, atr_period) = (deps.pivot_strength, deps.atr_period);
    // Solo para elegir el día (no sale nada de esto): las velas de la sesión ya cerradas.
    let accept = |bars: &[Candle], levels: &SessionLevels| {
        let atr = wilder_atr(bars, atr_period);
        let flow = session_flow(bars, &atr, levels, pivot_strength, &deps.cfg);
        let open = bars.partition_point(|c| c.start < levels.open);
        touches_from(&flow, open) >= need
    };
    let max = usize::try_from(cfg.max_draws).unwrap_or(usize::MAX);
    let drawn = match draw_day(store, split, &id, deps, &mut rng, max, accept).await {
        Ok(Some(d)) => d,
        Ok(None) => return Err(ReplayError::NoWindow(cfg.max_draws)),
        Err(DrawFail::NoData) => return Err(ReplayError::NoData(id.to_string())),
        Err(DrawFail::Store(e)) => return Err(ReplayError::Store(e)),
    };
    let (Some(session), Some(tick)) = (deps.sessions.get(&id), deps.cfg.ticks.get(&id)) else {
        return Err(ReplayError::NoData(id.to_string()));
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
        ReplayKind::Flow,
        lesson_id,
        seed,
        draw,
        drawn.bars,
        warmup,
    )?;
    s.flow = Some(FlowExam {
        session: session.clone(),
        day: drawn.day,
        tick: *tick,
        cfg: deps.cfg.clone(),
        pivot_strength,
        atr_period,
    });
    Ok(s)
}
