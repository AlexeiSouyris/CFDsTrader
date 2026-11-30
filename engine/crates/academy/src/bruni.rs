//! Práctica de las reglas de Bruni en el replay (#968): el alumno juzga, en la vela del cursor,
//! cada condición («¿el área de valor subió?», «¿cerró sobre el VAH?», «¿volumen eficiente?») y
//! el motor lo compara con la «Lente Bruni» (`cfds_backtest::research::bruni_lens`, las reglas
//! congeladas del programa 4). Función pura: la lente la calcula quien llama con las velas de la
//! sesión (no repinta: lo de la vela del cursor es lo mismo con o sin las velas posteriores).
//!
//! Educativo: juzgar bien las condiciones no dice nada de ganar; esas reglas no pasaron (10.7).

use std::collections::{BTreeMap, BTreeSet};

use cfds_backtest::research::bruni_lens::{
    LensCandle, LensInputs, LensRules, LensView, SideC, Status, bruni_lens,
};
use cfds_backtest::research::program4::{release_days, roll_days};
use cfds_backtest::research::program4_c::release_dates;
use cfds_backtest::research::{ChampionshipConfig, Program4Config};
use cfds_core::InstrumentId;
use cfds_market_data::{CandleSources, Session};
use chrono::TimeDelta;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::grade::{Rule, RuleCheck};
use crate::replay::{BarStore, OrderSide, ReplayError, ReplaySession};

/// Lo que necesita la lente en el replay: las reglas congeladas del programa 4, los vencimientos
/// del calendario público y la sesión de contado de cada instrumento de la práctica.
#[derive(Debug, Clone)]
pub struct LensDeps {
    pub cfg4: Program4Config,
    pub cfg: ChampionshipConfig,
    pub sources: CandleSources,
    pub sessions: BTreeMap<InstrumentId, Session>,
}

/// La lente de una sesión de replay con las velas **hasta `upto`** (el cursor mientras se juega;
/// la última vela al calificar), sin fechas: una fila por vela, con el número de vela de la
/// sesión. Las barras de 1 minuto y los datos fuertes salen de `store` hasta el cierre de la vela
/// `upto`. La estructura arranca en la primera vela de la sesión.
pub async fn session_lens<S: BarStore>(
    store: &S,
    s: &ReplaySession,
    upto: usize,
    deps: &LensDeps,
) -> Result<LensView, ReplayError> {
    let bars = if s.is_finished() {
        let all = s.all_bars()?;
        &all[..=upto.min(all.len() - 1)]
    } else {
        s.bars_until(upto)?
    };
    let id = &s.draw.instrument_id;
    let session = deps
        .sessions
        .get(id)
        .ok_or_else(|| ReplayError::Bad(format!("{id}: sin sesión para la lente")))?;
    let (first, last) = match (bars.first(), bars.last()) {
        (Some(f), Some(l)) => (f.start, l.end()),
        _ => return Err(ReplayError::Bad("sin velas".into())),
    };
    let minute = store
        .minute_bars(id, first - TimeDelta::days(5), last)
        .await
        .map_err(ReplayError::Store)?;
    let rolls = deps
        .sources
        .roll_instants(id, session, bars)
        .map_err(ReplayError::Bad)?;
    let rel_a = store
        .scheduled_releases(&deps.cfg4.strong_releases, false, last)
        .await
        .map_err(ReplayError::Store)?;
    let rel_c = store
        .scheduled_releases(&deps.cfg.strong_releases, true, last)
        .await
        .map_err(ReplayError::Store)?;
    let rolled = roll_days(session, &rolls);
    let excluded_a: BTreeSet<_> = rolled
        .union(&release_days(session, &rel_a))
        .copied()
        .collect();
    let excluded_c: BTreeSet<_> = rolled
        .union(&release_dates(session, &rel_c))
        .copied()
        .collect();
    let lens = bruni_lens(
        &LensInputs {
            m15: bars,
            bars: (!minute.is_empty()).then_some(minute.as_slice()),
            rolls: &rolls,
            session,
            excluded_a: &excluded_a,
            excluded_c: &excluded_c,
            show_from: 0,
            hide_dates: true,
        },
        &deps.cfg4,
        &deps.cfg,
    );
    Ok(LensView::new(
        id.to_string(),
        "replay".into(),
        None,
        LensRules::new(&deps.cfg4, &deps.cfg),
        lens,
    ))
}

/// Qué se juzga. Las condiciones de la estrategia C (H4.3) que Bruni explica en la pizarra, la
/// estructura y si se armó el setup completo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JudgementKey {
    Structure,
    Displacement,
    ValueAreaReturn,
    CloseBeyondPrevious,
    CloseBeyondValueArea,
    Volume,
    Setup,
}

/// `replay_judgement.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgementRequest {
    pub side: OrderSide,
    pub answers: BTreeMap<JudgementKey, bool>,
}

/// `replay_judgement.v1`: lo que juzgó el alumno, con el cursor del momento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judgement {
    pub judgement_id: u32,
    pub cursor: usize,
    pub side: OrderSide,
    pub answers: BTreeMap<JudgementKey, bool>,
}

/// Lo que dijo el motor de una condición.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineStatus {
    Met,
    NotMet,
    NoData,
    NotApplicable,
}

impl From<Status> for EngineStatus {
    fn from(s: Status) -> Self {
        match s {
            Status::Met => Self::Met,
            Status::NotMet => Self::NotMet,
            Status::NoData => Self::NoData,
            Status::NotApplicable => Self::NotApplicable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerGrade {
    pub key: JudgementKey,
    pub answer: bool,
    pub engine: EngineStatus,
    /// `None` si el motor no lo puede decir (sin datos o todavía no aplica): no cuenta.
    #[serde(deserialize_with = "Option::deserialize")]
    pub correct: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgementGrade {
    pub judgement_id: u32,
    pub cursor: usize,
    pub side: OrderSide,
    pub answers: Vec<AnswerGrade>,
}

/// El bloque `bruni` de `exam_result.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BruniGrade {
    /// Velas juzgadas (juicios).
    pub judged: usize,
    /// Respuestas que el motor puede corregir.
    pub counted: usize,
    pub correct: usize,
    #[serde(deserialize_with = "Option::deserialize")]
    pub accuracy_pct: Option<Decimal>,
    pub judgements: Vec<JudgementGrade>,
}

fn engine_status(side: &SideC, key: JudgementKey) -> EngineStatus {
    let c = &side.conditions;
    match key {
        JudgementKey::Structure => c.structure,
        JudgementKey::Displacement => c.displacement,
        JudgementKey::ValueAreaReturn => c.value_area_return,
        JudgementKey::CloseBeyondPrevious => c.close_beyond_previous,
        JudgementKey::CloseBeyondValueArea => c.close_beyond_value_area,
        JudgementKey::Volume => c.volume,
        JudgementKey::Setup => {
            if side.setup {
                Status::Met
            } else {
                Status::NotMet
            }
        }
    }
    .into()
}

/// Corrige los juicios contra la lente (`lens`, una fila por vela de la sesión, por `index`).
/// Devuelve el bloque y las reglas de la sesión: en un examen de Bruni, `enough_judgements`
/// (al menos `min` velas juzgadas) y `judgement_accuracy` (precisión ≥ `pass_pct`).
pub fn grade_judgements(
    judgements: &[Judgement],
    lens: &[LensCandle],
    pass_pct: Decimal,
    min: usize,
) -> (BruniGrade, Vec<RuleCheck>) {
    let mut out = Vec::new();
    let (mut counted, mut correct) = (0usize, 0usize);
    for j in judgements {
        let row = lens.iter().find(|c| c.index == j.cursor);
        let answers = j
            .answers
            .iter()
            .map(|(&key, &answer)| {
                let engine = row.map_or(EngineStatus::NoData, |r| {
                    engine_status(
                        match j.side {
                            OrderSide::Long => &r.c.long,
                            OrderSide::Short => &r.c.short,
                        },
                        key,
                    )
                });
                let truth = match engine {
                    EngineStatus::Met => Some(true),
                    EngineStatus::NotMet => Some(false),
                    EngineStatus::NoData | EngineStatus::NotApplicable => None,
                };
                let ok = truth.map(|t| t == answer);
                if let Some(ok) = ok {
                    counted += 1;
                    correct += usize::from(ok);
                }
                AnswerGrade {
                    key,
                    answer,
                    engine,
                    correct: ok,
                }
            })
            .collect();
        out.push(JudgementGrade {
            judgement_id: j.judgement_id,
            cursor: j.cursor,
            side: j.side,
            answers,
        });
    }
    let accuracy_pct = (counted > 0).then(|| {
        (Decimal::from(correct) * Decimal::ONE_HUNDRED / Decimal::from(counted))
            .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::ToZero)
            .normalize()
    });
    let judged = judgements
        .iter()
        .map(|j| j.cursor)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let rules = vec![
        RuleCheck {
            rule: Rule::EnoughJudgements,
            passed: judged >= min,
        },
        RuleCheck {
            rule: Rule::JudgementAccuracy,
            passed: accuracy_pct.is_some_and(|p| p >= pass_pct),
        },
    ];
    (
        BruniGrade {
            judged,
            counted,
            correct,
            accuracy_pct,
            judgements: out,
        },
        rules,
    )
}
