//! «Lente Bruni» (#968): cómo se ven, vela a vela, las reglas medibles de Gianluca Bruni que
//! congeló el programa 4 (`docs/analysis/2026-11-programa-4-preregistro.md`). **Educativa: no es
//! una señal de operar.** Las tres hipótesis (H4.1, H4.2 y H4.3) **no pasaron** (R029, R030 y
//! R033; lección 10.7 de la Academia).
//!
//! No define nada nuevo: usa las funciones de [`super::program4`] (estrategia A literal, H4.1:
//! cuerpo ≥ `body_points`) y de [`super::program4_c`] (estrategia C, H4.3) con los valores
//! congelados de `config/research.toml`. Por cada vela cerrada dice qué condición se cumple, cuál
//! no y cuál no se puede saber (sin volumen o sin perfil: los CFD de IG no traen volumen), y si se
//! armó el setup completo.
//!
//! ```text
//! velas de 15 m (+ barras de 1 min con volumen, si hay)  →  estructura, ATR, perfil por sesión
//!                                                        →  impulse_checks (A) y championship_lens (C)
//!                                                        →  LensView (bruni_lens.v1)
//! ```
//! Solo velas cerradas y funciones puras: lo de una vela se decide con lo conocido a su cierre y
//! no cambia cuando llegan velas nuevas (hay tests). La única diferencia con la investigación es
//! que la lente no pide la vela siguiente para ejecutar (ver [`super::program4_c::championship_lens`]).

use std::collections::BTreeSet;

use cfds_core::{Candle, FuturesBar};
use cfds_market_data::Session;
use cfds_strategy::Side;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

use super::program4::{
    BodyThreshold, ImpulseChecks, Structure, impulse_checks, segment_atr, structure,
};
use super::program4_c::{
    ChampionshipInputs, LensSide, Profile, ProfileContext, championship_lens, profile_contexts,
};
use super::{ChampionshipConfig, Program4Config};

/// Lo que necesita la lente. Las velas incluyen el calentamiento (estructura y ATR); la vista
/// devuelve desde `show_from`.
pub struct LensInputs<'a> {
    /// Velas de 15 m cerradas, en orden (con volumen si la fuente lo tiene).
    pub m15: &'a [Candle],
    /// Barras de 1 minuto con volumen para el perfil de la sesión (`None` = la fuente no tiene
    /// volumen, y el perfil no existe). Todas las que empiezan antes del cierre de la última vela.
    pub bars: Option<&'a [FuturesBar]>,
    /// Cambios de contrato (inicio de la primera vela del contrato nuevo).
    pub rolls: &'a [DateTime<Utc>],
    /// Sesión de contado (ventana de entrada).
    pub session: &'a Session,
    /// Días sin señales de A: roll y los datos fuertes de `[program4]`.
    pub excluded_a: &'a BTreeSet<NaiveDate>,
    /// Días sin señales de C: roll y los datos fuertes de `[program4_c]`.
    pub excluded_c: &'a BTreeSet<NaiveDate>,
    /// Primera vela que se devuelve.
    pub show_from: usize,
    /// `true` en el replay: las velas van sin fecha (solo su número).
    pub hide_dates: bool,
}

/// Estado de una condición en una vela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Met,
    NotMet,
    /// No se puede saber con estos datos (sin volumen, sin perfil, sin calentamiento).
    NoData,
    /// Todavía no aplica (por ejemplo, sin una vuelta al área de valor no hay secuencia).
    NotApplicable,
}

impl Status {
    fn of(ok: bool) -> Self {
        if ok { Self::Met } else { Self::NotMet }
    }

    fn opt(x: Option<bool>, none: Self) -> Self {
        x.map_or(none, Self::of)
    }
}

fn side_name(s: Side) -> &'static str {
    match s {
        Side::Long => "long",
        Side::Short => "short",
    }
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

/// Condiciones de la estrategia A (H4.1) en una vela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConditionsA {
    pub two_candles: Status,
    pub both_valid: Status,
    pub body: Status,
    pub structure: Status,
    pub window: Status,
    pub warmup: Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowA {
    /// Color de la vela anterior (el lado del impulso), o `None`.
    pub side: Option<&'static str>,
    pub conditions: ConditionsA,
    pub setup: bool,
    /// Stop de la estrategia (extremo opuesto de la primera vela) con el setup completo.
    pub stop: Option<String>,
}

/// Condiciones de la estrategia C (H4.3) de un lado en una vela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConditionsC {
    pub window: Status,
    pub structure: Status,
    pub displacement: Status,
    pub value_area_return: Status,
    pub structure_intact: Status,
    pub close_beyond_previous: Status,
    pub close_beyond_value_area: Status,
    pub volume: Status,
    pub first_or_reentry: Status,
    pub strong_data: Status,
    pub room: Status,
    pub warmup: Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SideC {
    pub conditions: ConditionsC,
    pub setup: bool,
    /// Extremo de la estructura de la secuencia (tope del objetivo), si se puede medir.
    pub extreme: Option<String>,
    /// Stop (el extremo opuesto de la vela) con el setup completo.
    pub stop: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowC {
    pub long: SideC,
    pub short: SideC,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileView {
    pub poc: String,
    pub vah: String,
    pub val: String,
}

impl From<Profile> for ProfileView {
    fn from(p: Profile) -> Self {
        Self {
            poc: dec(p.poc),
            vah: dec(p.vah),
            val: dec(p.val),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfilePair {
    pub previous: ProfileView,
    pub developing: ProfileView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructureView {
    pub current: Option<&'static str>,
    pub peripheral: Option<&'static str>,
}

/// Una vela de `bruni_lens.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LensCandle {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    pub structure: StructureView,
    pub profile: Option<ProfilePair>,
    pub a: RowA,
    pub c: RowC,
}

/// Los valores congelados que usa la lente (para mostrarlos al lado).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LensRules {
    pub body_points: String,
    pub min_valid_in_zone: usize,
    pub target_r_a: String,
    pub trigger_margin_points: String,
    pub volume_sma: usize,
    pub value_area: String,
    pub target_r_c: String,
}

impl LensRules {
    pub fn new(cfg4: &Program4Config, cfg: &ChampionshipConfig) -> Self {
        Self {
            body_points: dec(cfg4.body_points),
            min_valid_in_zone: cfg4.min_valid_in_zone,
            target_r_a: dec(cfg4.target_r),
            trigger_margin_points: dec(cfg.trigger_margin),
            volume_sma: cfg.volume_sma,
            value_area: dec(cfg.value_area),
            target_r_c: dec(cfg.target_r),
        }
    }
}

/// `contracts/bruni_lens.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LensView {
    pub instrument_id: String,
    /// `futures`, `ibkr`, `ig` o `replay`.
    pub source: String,
    pub timeframe: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    pub volume: bool,
    pub profile: bool,
    pub rules: LensRules,
    pub candles: Vec<LensCandle>,
}

impl LensView {
    /// La vista de `lens`. `as_of` = cierre de la última vela (`None` en el replay).
    pub fn new(
        instrument_id: String,
        source: String,
        as_of: Option<DateTime<Utc>>,
        rules: LensRules,
        lens: Lens,
    ) -> Self {
        Self {
            instrument_id,
            source,
            timeframe: "15m",
            as_of: as_of.map(utc),
            volume: lens.volume,
            profile: lens.profile,
            rules,
            candles: lens.candles,
        }
    }
}

/// Lo que calcula la lente sobre una serie (sin los datos de la vista: instrumento, fuente).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lens {
    /// Alguna vela trae volumen.
    pub volume: bool,
    /// Hubo barras de 1 minuto para el perfil.
    pub profile: bool,
    pub candles: Vec<LensCandle>,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn row_a(m15: &[Candle], t: usize, ch: &ImpulseChecks) -> RowA {
    let setup = ch.passes();
    let stop = match (setup, ch.side) {
        (true, Some(Side::Long)) => Some(dec(m15[t - 1].low)),
        (true, Some(Side::Short)) => Some(dec(m15[t - 1].high)),
        _ => None,
    };
    let na = |ok: bool| {
        if ch.side.is_none() {
            Status::NotApplicable
        } else {
            Status::of(ok)
        }
    };
    RowA {
        side: ch.side.map(side_name),
        conditions: ConditionsA {
            two_candles: na(ch.two_candles),
            both_valid: na(ch.both_valid),
            body: if ch.side.is_none() {
                Status::NotApplicable
            } else {
                Status::opt(ch.body, Status::NoData)
            },
            structure: na(ch.structure),
            window: na(ch.window),
            warmup: if ch.warmup {
                Status::Met
            } else {
                Status::NoData
            },
        },
        setup,
        stop,
    }
}

fn side_c(m15: &[Candle], t: usize, s: &LensSide, has_profile: bool, warm: bool) -> SideC {
    let ch = &s.checks;
    let no_profile = if has_profile {
        Status::NotApplicable
    } else {
        Status::NoData
    };
    let stop = s.setup.then(|| {
        dec(match s.side {
            Side::Long => m15[t].low,
            Side::Short => m15[t].high,
        })
    });
    SideC {
        conditions: ConditionsC {
            window: Status::of(ch.window),
            structure: Status::of(ch.structure),
            displacement: Status::opt(ch.displacement, Status::NoData),
            value_area_return: Status::opt(ch.value_area_return, Status::NoData),
            structure_intact: Status::of(ch.structure_intact),
            close_beyond_previous: Status::opt(ch.close_beyond_previous, Status::NotApplicable),
            close_beyond_value_area: Status::opt(ch.close_beyond_value_area, Status::NoData),
            volume: Status::opt(ch.volume, Status::NoData),
            first_or_reentry: Status::opt(ch.first_or_reentry, no_profile),
            strong_data: Status::of(ch.strong_data),
            room: Status::opt(ch.room, no_profile),
            warmup: if warm { Status::Met } else { Status::NoData },
        },
        setup: s.setup,
        extreme: ch.extreme.map(dec),
        stop,
    }
}

fn structure_view(s: Option<&Structure>) -> StructureView {
    StructureView {
        current: s.and_then(|x| x.current).map(side_name),
        peripheral: s.and_then(|x| x.peripheral).map(side_name),
    }
}

/// La lente sobre `i.m15` con los valores congelados del programa 4.
pub fn bruni_lens(i: &LensInputs<'_>, cfg4: &Program4Config, cfg: &ChampionshipConfig) -> Lens {
    let m15 = i.m15;
    let atr = segment_atr(m15, i.rolls, cfg4.atr_period);
    let (breakouts, states) = structure(m15, i.rolls, cfg4.min_valid_in_zone);
    let contexts: Vec<Option<ProfileContext>> = match i.bars {
        Some(bars) => profile_contexts(m15, bars, i.rolls, cfg),
        None => vec![None; m15.len()],
    };
    let entries = vec![true; m15.len()];
    let inputs = ChampionshipInputs {
        m15,
        session: i.session,
        entries: &entries,
        atr: &atr,
        breakouts: &breakouts,
        states: &states,
        rolls: i.rolls,
        contexts: &contexts,
        excluded: i.excluded_c,
    };
    let rows = championship_lens(&inputs, cfg4, cfg);
    let threshold = BodyThreshold::Points(cfg4.body_points);
    let candles = rows
        .iter()
        .skip(i.show_from)
        .map(|r| {
            let t = r.index;
            let a = impulse_checks(
                m15,
                i.session,
                &atr,
                &states,
                i.excluded_a,
                threshold,
                cfg4,
                t,
            );
            let warm = atr.get(t).copied().flatten().is_some();
            let has_profile = r.profile.is_some();
            LensCandle {
                index: t,
                start: (!i.hide_dates).then(|| utc(m15[t].start)),
                structure: structure_view(states.get(t)),
                profile: r.profile.map(|p| ProfilePair {
                    previous: p.previous.into(),
                    developing: p.developing.into(),
                }),
                a: row_a(m15, t, &a),
                c: RowC {
                    long: side_c(m15, t, &r.long, has_profile, warm),
                    short: side_c(m15, t, &r.short, has_profile, warm),
                },
            }
        })
        .collect();
    Lens {
        volume: m15.iter().any(|c| c.volume.is_some()),
        profile: i.bars.is_some_and(|b| !b.is_empty()),
        candles,
    }
}
