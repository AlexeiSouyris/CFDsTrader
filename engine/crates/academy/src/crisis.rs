//! Exámenes de crisis (#1040, `config/crisis_exams.toml`). El alumno revive un evento real con lo
//! que se sabía en cada punto de control y reparte probabilidades entre tramos del movimiento
//! siguiente. Se califica la calibración (Brier y log score contra la distribución uniforme),
//! nunca el P/L.
//!
//! - Solo velas cerradas (`end <= at`) e información con hora de publicación `<= at`.
//! - El cursor vive en el motor: el siguiente punto de control se ve recién después de responder
//!   el actual, y los resultados salen solo en la nota final.
//! - Un evento sin historia guardada suficiente, o que toca el fuera de muestra
//!   (`config/data_split.toml`, misma guardia que la investigación: `research_period`), queda
//!   como no disponible con el motivo. Nunca se completa un dato que falta.
//!
//! Contratos: `crisis_exam_catalog.v1`, `crisis_exam_view.v1`, `crisis_exam_result.v1`.

use std::collections::BTreeSet;
use std::future::Future;

use cfds_backtest::research_period;
use cfds_core::candle::utc_z;
use cfds_market_data::{Period, SplitConfig, plan};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, MathematicalOps};
use serde::{Deserialize, Serialize};

/// Decimales de las notas y de los movimientos que se muestran.
const SCALE: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CrisisError {
    #[error("config/crisis_exams.toml inválida: {0}")]
    Config(String),
    #[error("no hay un examen de crisis {0:?}")]
    UnknownEvent(String),
    #[error("examen no disponible: {0}")]
    Unavailable(String),
    #[error("error de datos: {0}")]
    Store(String),
    #[error("pedido inválido: {0}")]
    Bad(String),
    #[error("la sesión ya respondió todos los puntos de control")]
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tf {
    #[serde(rename = "1h")]
    H1,
    #[serde(rename = "1d")]
    D1,
}

impl Tf {
    pub fn duration(self) -> TimeDelta {
        match self {
            Tf::H1 => TimeDelta::hours(1),
            Tf::D1 => TimeDelta::days(1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub instrument_id: String,
    pub timeframe: Tf,
}

/// Una vela cerrada (`crisis_exam_view.v1#/$defs/bar`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bar {
    #[serde(with = "utc_z")]
    pub start: DateTime<Utc>,
    #[serde(with = "utc_z")]
    pub end: DateTime<Utc>,
    #[serde(with = "signed_decimal")]
    pub open: Decimal,
    #[serde(with = "signed_decimal")]
    pub high: Decimal,
    #[serde(with = "signed_decimal")]
    pub low: Decimal,
    #[serde(with = "signed_decimal")]
    pub close: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InfoSource {
    Briefing,
    Calendar,
    Vix,
    Ust10y,
}

/// Un dato con la hora desde la que era público (`crisis_exam_view.v1#/$defs/info_item`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfoItem {
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    pub source: InfoSource,
    pub text: String,
    #[serde(with = "opt_decimal")]
    pub value: Option<Decimal>,
}

/// Inicio de la primera y de la última vela guardada de una serie.
pub type SeriesRange = (DateTime<Utc>, DateTime<Utc>);

/// Lo que el examen lee de la base. En producción, el gateway.
pub trait CrisisStore: Sync {
    /// Inicio de la primera y de la última vela guardada de la serie, o `None`.
    fn range(
        &self,
        series: &Series,
    ) -> impl Future<Output = Result<Option<SeriesRange>, String>> + Send;
    /// Velas con inicio en `[from, to)`, en orden.
    fn bars(
        &self,
        series: &Series,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Bar>, String>> + Send;
    /// Calendario oficial, VIX y 10Y publicados en `[from, to]` (o del calendario: con hora
    /// programada en el tramo y ya anunciados), sin los resúmenes de la config.
    fn info(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<InfoItem>, String>> + Send;
}

// --- Config ---------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionCfg {
    pub instrument_id: String,
    pub timeframe: Tf,
    pub horizon_bars: usize,
    pub edges: Vec<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckpointCfg {
    pub at: DateTime<Utc>,
    pub questions: Vec<QuestionCfg>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefingCfg {
    pub at: DateTime<Utc>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventCfg {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub show_from: DateTime<Utc>,
    pub series: Vec<Series>,
    #[serde(default)]
    pub briefings: Vec<BriefingCfg>,
    pub checkpoints: Vec<CheckpointCfg>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassRule {
    #[serde(with = "signed_decimal")]
    pub min_brier_skill: Decimal,
    pub require_all_answered: bool,
    pub provisional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scoring {
    pub log_floor: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrisisConfig {
    pub version: u32,
    pub scoring: Scoring,
    pub pass: PassRule,
    pub events: Vec<EventCfg>,
}

impl CrisisConfig {
    pub fn from_toml(text: &str) -> Result<Self, CrisisError> {
        let cfg: Self = toml::from_str(text).map_err(|e| CrisisError::Config(e.to_string()))?;
        cfg.validate().map_err(CrisisError::Config)?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<(), String> {
        if self.version == 0 {
            return Err("version tiene que ser >= 1".into());
        }
        let f = self.scoring.log_floor;
        if f <= Decimal::ZERO || f >= Decimal::ONE {
            return Err("scoring.log_floor tiene que estar entre 0 y 1".into());
        }
        let mut ids = BTreeSet::new();
        for e in &self.events {
            let ok_id = e.id.len() >= 2
                && e.id.len() <= 41
                && e.id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !e.id.starts_with('-');
            if !ok_id || !ids.insert(e.id.clone()) {
                return Err(format!("{}: id inválido o repetido", e.id));
            }
            if e.title.trim().is_empty() || e.summary.trim().is_empty() {
                return Err(format!("{}: falta title o summary", e.id));
            }
            if e.series.is_empty() || e.checkpoints.is_empty() {
                return Err(format!("{}: sin series o sin puntos de control", e.id));
            }
            let series: BTreeSet<&Series> = e.series.iter().collect();
            if series.len() != e.series.len() {
                return Err(format!("{}: serie repetida", e.id));
            }
            let mut prev = e.show_from;
            for cp in &e.checkpoints {
                if cp.at <= prev {
                    return Err(format!(
                        "{}: los puntos de control van en orden y después de show_from",
                        e.id
                    ));
                }
                prev = cp.at;
                if cp.questions.is_empty() {
                    return Err(format!(
                        "{}: punto de control {} sin preguntas",
                        e.id, cp.at
                    ));
                }
                for q in &cp.questions {
                    let s = Series {
                        instrument_id: q.instrument_id.clone(),
                        timeframe: q.timeframe,
                    };
                    if !series.contains(&s) {
                        return Err(format!(
                            "{}: la pregunta de {} {:?} no está en series",
                            e.id, q.instrument_id, q.timeframe
                        ));
                    }
                    if q.horizon_bars == 0 || q.edges.is_empty() {
                        return Err(format!("{}: horizon_bars >= 1 y al menos un borde", e.id));
                    }
                    if q.edges.windows(2).any(|w| w[0] >= w[1]) {
                        return Err(format!("{}: los bordes van en orden creciente", e.id));
                    }
                }
            }
            for b in &e.briefings {
                if b.text.trim().is_empty() || b.at < e.show_from - TimeDelta::days(30) {
                    return Err(format!(
                        "{}: resumen vacío o muy anterior a show_from",
                        e.id
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn event(&self, id: &str) -> Result<&EventCfg, CrisisError> {
        self.events
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| CrisisError::UnknownEvent(id.to_owned()))
    }
}

// --- Datos de un evento ---------------------------------------------------------------------

/// El resultado de una pregunta: nunca sale antes de la nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub base_close: Decimal,
    pub close: Decimal,
    pub end: DateTime<Utc>,
}

/// Lo que se carga de un evento disponible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventData {
    pub event: EventCfg,
    pub bars: Vec<(Series, Vec<Bar>)>,
    pub info: Vec<InfoItem>,
    /// Por punto de control, el resultado de cada pregunta.
    pub outcomes: Vec<Vec<Outcome>>,
}

/// Holgura de calendario para encontrar `n` velas después de un momento (fines de semana y
/// feriados incluidos).
fn span(tf: Tf, n: usize) -> TimeDelta {
    tf.duration() * i32::try_from(n).unwrap_or(i32::MAX) * 3 + TimeDelta::days(7)
}

/// Carga un evento y comprueba que se pueda rendir. `Err(Unavailable)` con el motivo si falta
/// historia, si una pregunta no tiene base o resultado, o si algo toca el fuera de muestra.
pub async fn load_event<S: CrisisStore>(
    store: &S,
    split: &SplitConfig,
    event: &EventCfg,
) -> Result<EventData, CrisisError> {
    let unavailable = |m: String| CrisisError::Unavailable(m);
    let last_cp = event
        .checkpoints
        .last()
        .map(|c| c.at)
        .unwrap_or(event.show_from);
    let mut bars = Vec::new();
    let mut latest_end = last_cp;
    let mut oos: Option<DateTime<Utc>> = None;
    let mut plans = Vec::new();
    for s in &event.series {
        let label = format!("{} {}", s.instrument_id, tf_text(s.timeframe));
        let (first, last) = store
            .range(s)
            .await
            .map_err(CrisisError::Store)?
            .ok_or_else(|| unavailable(format!("no hay velas guardadas de {label}")))?;
        if first > event.show_from {
            return Err(unavailable(format!(
                "las velas guardadas de {label} empiezan el {}, después del inicio del evento",
                first.date_naive()
            )));
        }
        let p = plan(first, last, split)
            .map_err(|e| unavailable(format!("{label}: sin período de investigación ({e})")))?;
        oos = Some(oos.map_or(p.out_of_sample.start, |o| o.min(p.out_of_sample.start)));
        let horizon = event
            .checkpoints
            .iter()
            .flat_map(|c| &c.questions)
            .filter(|q| q.instrument_id == s.instrument_id && q.timeframe == s.timeframe)
            .map(|q| q.horizon_bars)
            .max()
            .unwrap_or(0);
        let to = last_cp + span(s.timeframe, horizon.max(1));
        let got = store
            .bars(s, event.show_from, to)
            .await
            .map_err(CrisisError::Store)?;
        if !got.iter().any(|b| b.end <= event.checkpoints[0].at) {
            return Err(unavailable(format!(
                "no hay velas de {label} antes del primer punto de control"
            )));
        }
        bars.push((s.clone(), got));
        plans.push(p);
    }
    let mut outcomes = Vec::new();
    for cp in &event.checkpoints {
        let mut row = Vec::new();
        for q in &cp.questions {
            let series = bars
                .iter()
                .find(|(s, _)| s.instrument_id == q.instrument_id && s.timeframe == q.timeframe)
                .map(|(_, b)| b.as_slice())
                .unwrap_or_default();
            let label = format!("{} {}", q.instrument_id, tf_text(q.timeframe));
            let base = series
                .iter()
                .rev()
                .find(|b| b.end <= cp.at)
                .ok_or_else(|| unavailable(format!("{label}: sin vela cerrada en {}", cp.at)))?;
            // Un hueco largo antes del punto de control es un dato que falta, no un fin de
            // semana: el examen no se arma.
            if cp.at - base.end > TimeDelta::days(4) {
                return Err(unavailable(format!(
                    "{label}: la última vela antes de {} cerró el {}",
                    cp.at, base.end
                )));
            }
            let next = series
                .iter()
                .filter(|b| b.end > cp.at)
                .nth(q.horizon_bars - 1)
                .ok_or_else(|| {
                    unavailable(format!("{label}: faltan velas después de {}", cp.at))
                })?;
            if base.close <= Decimal::ZERO || next.close <= Decimal::ZERO {
                return Err(unavailable(format!("{label}: precio no positivo")));
            }
            latest_end = latest_end.max(next.end);
            row.push(Outcome {
                base_close: base.close,
                close: next.close,
                end: next.end,
            });
        }
        outcomes.push(row);
    }
    let window = Period {
        start: event.show_from,
        end: latest_end,
    };
    for p in &plans {
        if research_period(window, p).is_err() {
            return Err(unavailable(format!(
                "toca el fuera de muestra (empieza el {})",
                oos.map(|o| o.date_naive().to_string()).unwrap_or_default()
            )));
        }
    }
    let mut info = store
        .info(event.show_from, last_cp)
        .await
        .map_err(CrisisError::Store)?;
    info.extend(event.briefings.iter().map(|b| InfoItem {
        at: b.at,
        source: InfoSource::Briefing,
        text: b.text.clone(),
        value: None,
    }));
    info.retain(|i| i.at <= last_cp);
    info.sort_by_key(|i| i.at);
    Ok(EventData {
        event: event.clone(),
        bars,
        info,
        outcomes,
    })
}

fn tf_text(tf: Tf) -> &'static str {
    match tf {
        Tf::H1 => "1h",
        Tf::D1 => "1d",
    }
}

// --- Catálogo -------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSummary {
    pub id: String,
    pub title: String,
    pub summary: String,
    #[serde(with = "utc_z")]
    pub show_from: DateTime<Utc>,
    pub series: Vec<Series>,
    pub checkpoints: usize,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceId {
    Briefing,
    Calendar,
    Vix,
    Ust10y,
    News,
    Gdelt,
    Chokepoints,
    Eia,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceInfo {
    pub id: SourceId,
    pub name: String,
    #[serde(with = "opt_utc_z")]
    pub first_available_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

/// `crisis_exam_catalog.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: u32,
    pub pass: PassRule,
    pub events: Vec<EventSummary>,
    pub sources: Vec<SourceInfo>,
}

/// El catálogo con la disponibilidad de cada evento según los datos guardados. `sources` lo arma
/// quien lee la base (primer dato de cada fuente).
pub async fn catalog<S: CrisisStore>(
    store: &S,
    split: &SplitConfig,
    cfg: &CrisisConfig,
    sources: Vec<SourceInfo>,
) -> Result<Catalog, CrisisError> {
    let mut events = Vec::new();
    for e in &cfg.events {
        let reason = match load_event(store, split, e).await {
            Ok(_) => None,
            Err(CrisisError::Unavailable(m)) => Some(m),
            Err(other) => return Err(other),
        };
        events.push(EventSummary {
            id: e.id.clone(),
            title: e.title.clone(),
            summary: e.summary.clone(),
            show_from: e.show_from,
            series: e.series.clone(),
            checkpoints: e.checkpoints.len(),
            available: reason.is_none(),
            reason,
        });
    }
    Ok(Catalog {
        version: cfg.version,
        pass: cfg.pass.clone(),
        events,
        sources,
    })
}

// --- Sesión ---------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bucket {
    #[serde(with = "opt_decimal")]
    pub lower_pct: Option<Decimal>,
    #[serde(with = "opt_decimal")]
    pub upper_pct: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionView {
    pub id: String,
    pub instrument_id: String,
    pub timeframe: Tf,
    pub horizon_bars: usize,
    #[serde(with = "signed_decimal")]
    pub base_close: Decimal,
    pub buckets: Vec<Bucket>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesView {
    pub instrument_id: String,
    pub timeframe: Tf,
    pub bars: Vec<Bar>,
}

/// `crisis_exam_view.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub session_id: String,
    pub event_id: String,
    pub title: String,
    pub checkpoint_index: usize,
    pub checkpoints: usize,
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    pub finished: bool,
    pub series: Vec<SeriesView>,
    pub info: Vec<InfoItem>,
    pub questions: Vec<QuestionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRequest {
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forecast {
    pub question_id: String,
    pub probabilities_pct: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForecastRequest {
    pub checkpoint_index: usize,
    pub forecasts: Vec<Forecast>,
}

/// Una sesión abierta. El cursor (`cursor`) es el punto de control actual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrisisSession {
    pub id: String,
    data: EventData,
    cursor: usize,
    answers: Vec<Vec<Option<Vec<u32>>>>,
}

fn buckets(edges: &[Decimal]) -> Vec<Bucket> {
    let mut out = Vec::with_capacity(edges.len() + 1);
    let mut lower = None;
    for e in edges {
        out.push(Bucket {
            lower_pct: lower,
            upper_pct: Some(*e),
        });
        lower = Some(*e);
    }
    out.push(Bucket {
        lower_pct: lower,
        upper_pct: None,
    });
    out
}

/// Índice del tramo de `r`: el primero cuyo borde superior es mayor que `r`.
fn bucket_of(edges: &[Decimal], r: Decimal) -> usize {
    edges.iter().take_while(|e| r >= **e).count()
}

fn question_id(event: &str, cp: usize, q: usize) -> String {
    format!("{event}.{}.{}", cp + 1, q + 1)
}

impl CrisisSession {
    pub fn new(id: String, data: EventData) -> Self {
        let answers = data
            .event
            .checkpoints
            .iter()
            .map(|c| vec![None; c.questions.len()])
            .collect();
        Self {
            id,
            data,
            cursor: 0,
            answers,
        }
    }

    fn checkpoints(&self) -> &[CheckpointCfg] {
        &self.data.event.checkpoints
    }

    pub fn view(&self) -> View {
        let cps = self.checkpoints();
        let finished = self.cursor >= cps.len();
        let k = self.cursor.min(cps.len() - 1);
        let at = cps[k].at;
        let event = &self.data.event;
        let questions = if finished {
            Vec::new()
        } else {
            cps[k]
                .questions
                .iter()
                .zip(&self.data.outcomes[k])
                .enumerate()
                .map(|(i, (q, o))| QuestionView {
                    id: question_id(&event.id, k, i),
                    instrument_id: q.instrument_id.clone(),
                    timeframe: q.timeframe,
                    horizon_bars: q.horizon_bars,
                    base_close: o.base_close,
                    buckets: buckets(&q.edges),
                })
                .collect()
        };
        View {
            session_id: self.id.clone(),
            event_id: event.id.clone(),
            title: event.title.clone(),
            checkpoint_index: self.cursor,
            checkpoints: cps.len(),
            at,
            finished,
            series: self
                .data
                .bars
                .iter()
                .map(|(s, bars)| SeriesView {
                    instrument_id: s.instrument_id.clone(),
                    timeframe: s.timeframe,
                    bars: bars.iter().filter(|b| b.end <= at).cloned().collect(),
                })
                .collect(),
            info: self
                .data
                .info
                .iter()
                .filter(|i| i.at <= at)
                .cloned()
                .collect(),
            questions,
        }
    }

    /// Guarda las respuestas del punto de control actual y avanza al siguiente.
    pub fn forecast(&mut self, req: ForecastRequest) -> Result<View, CrisisError> {
        let n = self.checkpoints().len();
        if self.cursor >= n {
            return Err(CrisisError::Finished);
        }
        if req.checkpoint_index != self.cursor {
            return Err(CrisisError::Bad(format!(
                "el punto de control actual es {}",
                self.cursor
            )));
        }
        let cp = &self.checkpoints()[self.cursor];
        if req.forecasts.len() != cp.questions.len() {
            return Err(CrisisError::Bad(
                "hace falta una distribución por pregunta".into(),
            ));
        }
        let mut row = Vec::with_capacity(cp.questions.len());
        for (i, (q, f)) in cp.questions.iter().zip(&req.forecasts).enumerate() {
            let id = question_id(&self.data.event.id, self.cursor, i);
            if f.question_id != id {
                return Err(CrisisError::Bad(format!("se esperaba la pregunta {id}")));
            }
            if f.probabilities_pct.len() != q.edges.len() + 1 {
                return Err(CrisisError::Bad(format!(
                    "{id}: una probabilidad por tramo"
                )));
            }
            if f.probabilities_pct.iter().any(|p| *p > 100)
                || f.probabilities_pct.iter().sum::<u32>() != 100
            {
                return Err(CrisisError::Bad(format!(
                    "{id}: probabilidades en % que suman 100"
                )));
            }
            row.push(Some(f.probabilities_pct.clone()));
        }
        self.answers[self.cursor] = row;
        self.cursor += 1;
        Ok(self.view())
    }

    /// La nota (`crisis_exam_result.v1`). Se puede pedir en cualquier momento; lo no respondido
    /// cuenta como no respondido.
    pub fn grade(
        &self,
        scoring: &Scoring,
        pass: &PassRule,
        version: u32,
        now: DateTime<Utc>,
    ) -> ExamResult {
        let event = &self.data.event;
        let mut questions = Vec::new();
        let (mut sum_b, mut sum_bu, mut sum_l, mut sum_lu) =
            (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        let mut answered = 0u32;
        let mut total = 0u32;
        for (k, cp) in event.checkpoints.iter().enumerate() {
            for (i, q) in cp.questions.iter().enumerate() {
                total += 1;
                let o = &self.data.outcomes[k][i];
                let r = (o.close / o.base_close - Decimal::ONE) * Decimal::ONE_HUNDRED;
                let realized = bucket_of(&q.edges, r);
                let n_buckets = q.edges.len() + 1;
                let s = score(scoring, n_buckets, realized, self.answers[k][i].as_deref());
                if let (Some(b), Some(l)) = (s.brier, s.log) {
                    answered += 1;
                    sum_b += b;
                    sum_bu += s.brier_uniform;
                    sum_l += l;
                    sum_lu += s.log_uniform;
                }
                questions.push(GradedQuestion {
                    id: question_id(&event.id, k, i),
                    checkpoint_index: k,
                    instrument_id: q.instrument_id.clone(),
                    timeframe: q.timeframe,
                    horizon_bars: q.horizon_bars,
                    base_close: o.base_close,
                    outcome_close: o.close,
                    outcome_end: o.end,
                    move_pct: r.round_dp(SCALE),
                    realized_bucket: realized,
                    probabilities_pct: self.answers[k][i].clone(),
                    brier: s.brier.map(|v| v.round_dp(SCALE)),
                    brier_uniform: s.brier_uniform.round_dp(SCALE),
                    log_score: s.log.map(|v| v.round_dp(SCALE)),
                    log_score_uniform: s.log_uniform.round_dp(SCALE),
                });
            }
        }
        let n = Decimal::from(answered);
        let mean = |x: Decimal| (answered > 0).then(|| x / n);
        let mean_b = mean(sum_b);
        let mean_bu = mean(sum_bu);
        let skill = match (mean_b, mean_bu) {
            (Some(b), Some(u)) if u > Decimal::ZERO => Some(Decimal::ONE - b / u),
            _ => None,
        };
        let complete = !pass.require_all_answered || answered == total;
        let passed = complete && skill.is_some_and(|s| s >= pass.min_brier_skill);
        ExamResult {
            session_id: self.id.clone(),
            event_id: event.id.clone(),
            version,
            passed,
            provisional: pass.provisional,
            answered,
            questions,
            mean_brier: mean_b.map(|v| v.round_dp(SCALE)),
            mean_brier_uniform: mean_bu.map(|v| v.round_dp(SCALE)),
            brier_skill: skill.map(|v| v.round_dp(SCALE)),
            mean_log_score: mean(sum_l).map(|v| v.round_dp(SCALE)),
            mean_log_score_uniform: mean(sum_lu).map(|v| v.round_dp(SCALE)),
            graded_at: now,
        }
    }
}

/// Notas de una pregunta: Brier multicategoría `Σ (p_i − o_i)²` y log score `ln(max(p_real, piso))`,
/// las del alumno (si respondió) y las de la distribución uniforme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionScore {
    pub brier: Option<Decimal>,
    pub brier_uniform: Decimal,
    pub log: Option<Decimal>,
    pub log_uniform: Decimal,
}

pub fn score(
    scoring: &Scoring,
    n_buckets: usize,
    realized: usize,
    pct: Option<&[u32]>,
) -> QuestionScore {
    let k = Decimal::from(n_buckets);
    let uniform_p = Decimal::ONE / k;
    let brier_uniform = Decimal::ONE - uniform_p;
    let ln = |p: Decimal| p.max(scoring.log_floor).ln();
    let (brier, log) = match pct {
        Some(ps) => {
            let probs: Vec<Decimal> = ps
                .iter()
                .map(|p| Decimal::from(*p) / Decimal::ONE_HUNDRED)
                .collect();
            let b = probs
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let o = if i == realized {
                        Decimal::ONE
                    } else {
                        Decimal::ZERO
                    };
                    (*p - o) * (*p - o)
                })
                .sum::<Decimal>();
            (Some(b), Some(ln(probs[realized])))
        }
        None => (None, None),
    };
    QuestionScore {
        brier,
        brier_uniform,
        log,
        log_uniform: ln(uniform_p),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradedQuestion {
    pub id: String,
    pub checkpoint_index: usize,
    pub instrument_id: String,
    pub timeframe: Tf,
    pub horizon_bars: usize,
    #[serde(with = "signed_decimal")]
    pub base_close: Decimal,
    #[serde(with = "signed_decimal")]
    pub outcome_close: Decimal,
    #[serde(with = "utc_z")]
    pub outcome_end: DateTime<Utc>,
    #[serde(with = "signed_decimal")]
    pub move_pct: Decimal,
    pub realized_bucket: usize,
    pub probabilities_pct: Option<Vec<u32>>,
    #[serde(with = "opt_decimal")]
    pub brier: Option<Decimal>,
    #[serde(with = "signed_decimal")]
    pub brier_uniform: Decimal,
    #[serde(with = "opt_decimal")]
    pub log_score: Option<Decimal>,
    #[serde(with = "signed_decimal")]
    pub log_score_uniform: Decimal,
}

/// `crisis_exam_result.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExamResult {
    pub session_id: String,
    pub event_id: String,
    pub version: u32,
    pub passed: bool,
    pub provisional: bool,
    pub answered: u32,
    pub questions: Vec<GradedQuestion>,
    #[serde(with = "opt_decimal")]
    pub mean_brier: Option<Decimal>,
    #[serde(with = "opt_decimal")]
    pub mean_brier_uniform: Option<Decimal>,
    #[serde(with = "opt_decimal")]
    pub brier_skill: Option<Decimal>,
    #[serde(with = "opt_decimal")]
    pub mean_log_score: Option<Decimal>,
    #[serde(with = "opt_decimal")]
    pub mean_log_score_uniform: Option<Decimal>,
    #[serde(with = "utc_z")]
    pub graded_at: DateTime<Utc>,
}

/// Las fuentes del catálogo, con el primer dato guardado de cada una. La EIA guardada son
/// valores revisados: mostrarlos con la hora de la primera publicación sería mirar el futuro.
pub fn sources(first: impl Fn(SourceId) -> Option<DateTime<Utc>>) -> Vec<SourceInfo> {
    use SourceId::*;
    let rows: [(SourceId, &str, Option<&str>); 8] = [
        (
            Briefing,
            "Resumen del evento (config, hora conservadora)",
            None,
        ),
        (Calendar, "Calendario oficial (FOMC, CPI, empleo)", None),
        (Vix, "VIX (cierre diario de Cboe)", None),
        (Ust10y, "Rendimiento del bono del Tesoro a 10 años", None),
        (
            News,
            "Noticias",
            Some("Sin historia guardada en las fechas de estos eventos."),
        ),
        (
            Gdelt,
            "GDELT",
            Some("Sin historia guardada en las fechas de estos eventos."),
        ),
        (
            Chokepoints,
            "Pasos estrechos (PortWatch)",
            Some("Sin historia guardada en las fechas de estos eventos."),
        ),
        (
            Eia,
            "EIA semanal",
            Some(
                "Solo hay valores revisados, no la primera lectura: no se muestran para no mirar el futuro.",
            ),
        ),
    ];
    rows.into_iter()
        .map(|(id, name, note)| SourceInfo {
            id,
            name: name.to_owned(),
            first_available_at: if id == Briefing { None } else { first(id) },
            note: note.map(str::to_owned),
        })
        .collect()
}

mod opt_decimal {
    use rust_decimal::Decimal;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Decimal>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(d) => s.serialize_str(&d.normalize().to_string()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Decimal>, D::Error> {
        let v: Option<String> = Option::deserialize(d)?;
        v.map(|s| s.parse().map_err(serde::de::Error::custom))
            .transpose()
    }
}

mod opt_utc_z {
    use chrono::{DateTime, SecondsFormat, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(t) => s.serialize_str(&t.to_rfc3339_opts(SecondsFormat::AutoSi, true)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        let v: Option<String> = Option::deserialize(d)?;
        v.map(|s| s.parse().map_err(serde::de::Error::custom))
            .transpose()
    }
}

/// Decimal como string, con signo: movimientos, log scores y la habilidad pueden ser negativos
/// (`cfds_core::decimal_str` solo admite valores >= 0).
mod signed_decimal {
    use rust_decimal::Decimal;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Decimal, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.normalize().to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}
