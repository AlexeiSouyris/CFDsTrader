//! Barrido de variantes (#1028): la misma estrategia con pequeños ajustes de sus parámetros, en
//! varios mercados a la vez (`contracts/backtest_sweep.v1.schema.json`). **No hay otro backtest**:
//! cada variante corre por [`crate::replay::timeline`] (la confluencia con `run_checked`, o una
//! spec del Laboratorio con `plans_from_spec` + `run_plans`), con el módulo de riesgo y todos los
//! costos; acá solo se arma la grilla y se resume lo que sale.
//!
//! ```text
//! config/backtest_sweep.toml → ejes: factores sobre la spec ([lab]) o valores de strategy.toml
//!   y backtest.toml ([[confluence]]; nunca risk.toml)
//! grilla = producto de los ejes, la base primero; si pasa max_variants, a intervalos parejos
//! cada (mercado, variante) → timeline → curva diaria del capital realizado + métricas
//! resumen: ranking, la mejor con su etiqueta de sesgo de selección y la fila del registro
//! ```
//! Exploratorio: no elige ni cambia ningún parámetro, no vota y no gasta el presupuesto global.
//! El Sharpe deflactado usa el N del proyecto más todas las variantes planeadas del barrido.
//! Funciones puras, sin base ni red: la misma entrada da la misma salida.

mod run;

pub use run::{
    Best, CurvePoint, DetailPoint, MarketInputs, Outcome, Ranked, ReturnSpread, Summary,
    SweepContext, VariantMetrics, VariantRun, detail_curve, run_variant, summarize, summary,
};

use std::collections::BTreeMap;

use cfds_core::InstrumentId;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::ParamFile;
use crate::lab::StrategyCatalog;
use crate::lab::catalog::ParamKind;
use crate::lab::spec::{ParamValue, StrategySpec};

/// «mejor de N variantes en muestra — sesgo de selección, no es una predicción».
pub fn selection_bias_label(n: usize) -> String {
    format!("mejor de {n} variantes en muestra — sesgo de selección, no es una predicción")
}

/// Un eje de la confluencia: una clave que ya existe en `strategy.toml` o `backtest.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfluenceAxis {
    pub file: ParamFile,
    pub key: String,
    pub values: Vec<toml::Value>,
}

/// `config/backtest_sweep.toml`, validado al arrancar.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepConfig {
    pub period_days: u32,
    pub warmup_days: u32,
    pub max_variants: usize,
    pub max_markets: usize,
    pub default_markets: Vec<InstrumentId>,
    pub curve_points: usize,
    pub chunk_points: usize,
    pub detail_points: usize,
    pub max_running: usize,
    pub workers: usize,
    pub max_body_bytes: usize,
    /// Factores por `bloque.parámetro`.
    pub lab: BTreeMap<String, Vec<Decimal>>,
    pub confluence: Vec<ConfluenceAxis>,
}

impl SweepConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            sweep: RawSweep,
            lab: BTreeMap<String, Vec<String>>,
            confluence: Vec<RawAxis>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSweep {
            period_days: u32,
            warmup_days: u32,
            max_variants: usize,
            max_markets: usize,
            default_markets: Vec<InstrumentId>,
            curve_points: usize,
            chunk_points: usize,
            detail_points: usize,
            max_running: usize,
            workers: usize,
            max_body_bytes: usize,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawAxis {
            file: ParamFile,
            key: String,
            values: Vec<toml::Value>,
        }
        let bad = |m: String| format!("backtest_sweep.toml: {m}");
        let r: Raw = toml::from_str(text).map_err(|e| bad(e.to_string()))?;
        let s = r.sweep;
        if s.period_days == 0
            || s.warmup_days == 0
            || s.max_markets == 0
            || s.chunk_points == 0
            || s.max_running == 0
            || s.workers == 0
            || s.max_body_bytes == 0
        {
            return Err(bad("los valores de [sweep] tienen que ser > 0".into()));
        }
        if s.max_variants < 2 || s.curve_points < 2 || s.detail_points < 2 {
            return Err(bad(
                "max_variants, curve_points y detail_points: al menos 2".into(),
            ));
        }
        let mut seen = s.default_markets.clone();
        seen.sort();
        seen.dedup();
        if s.default_markets.is_empty()
            || seen.len() != s.default_markets.len()
            || s.default_markets.len() > s.max_markets
        {
            return Err(bad(
                "default_markets: sin repetidos, al menos 1 y no más que max_markets".into(),
            ));
        }
        let mut lab = BTreeMap::new();
        for (key, factors) in r.lab {
            if key.split('.').count() != 2 || key.split('.').any(str::is_empty) {
                return Err(bad(format!("[lab] {key}: tiene que ser bloque.parámetro")));
            }
            let mut fs = Vec::new();
            for f in &factors {
                let d: Decimal = f
                    .parse()
                    .map_err(|_| bad(format!("[lab] {key}: {f} no es un decimal")))?;
                if d <= Decimal::ZERO || fs.contains(&d) {
                    return Err(bad(format!("[lab] {key}: factores > 0 y sin repetir")));
                }
                fs.push(d);
            }
            if fs.is_empty() {
                return Err(bad(format!("[lab] {key}: sin factores")));
            }
            lab.insert(key, fs);
        }
        let mut confluence = Vec::new();
        for a in r.confluence {
            if a.file == ParamFile::Risk {
                return Err(bad(format!(
                    "[[confluence]] {}: el riesgo no se barre (risk.toml)",
                    a.key
                )));
            }
            if a.values.is_empty() {
                return Err(bad(format!("[[confluence]] {}: sin valores", a.key)));
            }
            confluence.push(ConfluenceAxis {
                file: a.file,
                key: a.key,
                values: a.values,
            });
        }
        Ok(Self {
            period_days: s.period_days,
            warmup_days: s.warmup_days,
            max_variants: s.max_variants,
            max_markets: s.max_markets,
            default_markets: s.default_markets,
            curve_points: s.curve_points,
            chunk_points: s.chunk_points,
            detail_points: s.detail_points,
            max_running: s.max_running,
            workers: s.workers,
            max_body_bytes: s.max_body_bytes,
            lab,
            confluence,
        })
    }
}

/// N del proyecto: el `dsr_trials` más alto de `config/research.toml` (nunca baja, así que es el
/// último; lo verifica `tools/research/check_dsr_trials.py`).
pub fn project_trials(research_toml: &str) -> Result<u32, String> {
    let t: toml::Table = toml::from_str(research_toml).map_err(|e| e.to_string())?;
    t.values()
        .filter_map(|v| v.as_table()?.get("dsr_trials")?.as_integer())
        .filter_map(|n| u32::try_from(n).ok())
        .max()
        .ok_or_else(|| "research.toml sin dsr_trials".into())
}

/// Un parámetro de la variante: su valor y el de la base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantParam {
    pub key: String,
    pub base: String,
    pub value: String,
}

/// `variant_def` del contrato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantDef {
    pub id: usize,
    pub label: String,
    pub base: bool,
    pub params: Vec<VariantParam>,
}

/// Lo que cambia una variante.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantPlan {
    /// La spec ajustada (el mercado y el período los pone cada corrida).
    Lab(Box<StrategySpec>),
    /// Valores pisados en `strategy.toml` / `backtest.toml`.
    Confluence(Vec<(ParamFile, String, toml::Value)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub def: VariantDef,
    pub plan: VariantPlan,
}

/// Índices de la grilla (producto de ejes de `lens` opciones; la opción 0 es la base), con la
/// base primero y como mucho `max`: si hay más, a intervalos parejos. Determinista.
pub fn grid(lens: &[usize], max: usize) -> Vec<Vec<usize>> {
    let total = lens
        .iter()
        .try_fold(1usize, |acc, n| acc.checked_mul((*n).max(1)))
        .unwrap_or(usize::MAX);
    let decode = |mut k: usize| -> Vec<usize> {
        // el último eje cambia más rápido (odómetro)
        let mut out = vec![0; lens.len()];
        for (slot, n) in out.iter_mut().zip(lens).rev() {
            let n = (*n).max(1);
            *slot = k % n;
            k /= n;
        }
        out
    };
    if total <= max {
        return (0..total).map(decode).collect();
    }
    let (rest, picks) = (total - 1, max.saturating_sub(1));
    let mut out = vec![decode(0)];
    // 1 + j·rest/picks: crece estrictamente porque rest > picks
    out.extend((0..picks).map(|j| decode(1 + j * rest / picks)));
    out
}

fn round_int(d: Decimal) -> Option<i64> {
    d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_string()
        .parse()
        .ok()
}

fn param_text(v: &ParamValue) -> String {
    match v {
        ParamValue::Integer(i) => i.to_string(),
        ParamValue::Boolean(b) => b.to_string(),
        ParamValue::Text(s) => s.clone(),
    }
}

/// Dónde está un parámetro en la spec: (ranura, índice del bloque, nombre).
#[derive(Clone, Copy)]
enum Where {
    Entry(usize),
    Filter(usize),
    Stop,
    Exit,
}

fn block_mut(spec: &mut StrategySpec, w: Where) -> Option<&mut crate::lab::spec::Block> {
    match w {
        Where::Entry(i) => spec.entry.get_mut(i),
        Where::Filter(i) => spec.filters.get_mut(i),
        Where::Stop => Some(&mut spec.stop),
        Where::Exit => Some(&mut spec.exit),
    }
}

/// Las opciones de un parámetro numérico: la base y cada `base × factor` redondeado y recortado
/// al rango del catálogo, sin repetir.
fn options(
    base: &ParamValue,
    kind: Option<&ParamKind>,
    factors: &[Decimal],
) -> Option<Vec<ParamValue>> {
    let mut out = vec![base.clone()];
    for f in factors {
        let v = match (base, kind) {
            (ParamValue::Integer(b), Some(ParamKind::Integer { min, max, .. })) => {
                ParamValue::Integer(round_int(Decimal::from(*b) * f)?.clamp(*min, *max))
            }
            (ParamValue::Text(s), Some(ParamKind::Decimal { min, max, .. })) => {
                let b: Decimal = s.parse().ok()?;
                let v = (b * f).round_dp(4).clamp(*min, *max).normalize();
                ParamValue::Text(v.to_string())
            }
            _ => return None,
        };
        if !out.contains(&v) {
            out.push(v);
        }
    }
    Some(out)
}

/// Las variantes de una spec del Laboratorio (ver el módulo). La base primero.
pub fn lab_variants(
    spec: &StrategySpec,
    cfg: &SweepConfig,
    catalog: &StrategyCatalog,
) -> Vec<Variant> {
    let blocks: Vec<(Where, &crate::lab::spec::Block)> = spec
        .entry
        .iter()
        .enumerate()
        .map(|(i, b)| (Where::Entry(i), b))
        .chain(
            spec.filters
                .iter()
                .enumerate()
                .map(|(i, b)| (Where::Filter(i), b)),
        )
        .chain([(Where::Stop, &spec.stop), (Where::Exit, &spec.exit)])
        .collect();
    let mut axes: Vec<(Where, String, String, Vec<ParamValue>)> = Vec::new();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for (w, b) in blocks {
        for (name, value) in &b.params {
            let key = format!("{}.{name}", b.kind);
            let Some(factors) = cfg.lab.get(&key) else {
                continue;
            };
            let kind = catalog
                .block(&b.kind)
                .and_then(|s| s.params.iter().find(|p| &p.name == name))
                .map(|p| &p.kind);
            let Some(opts) = options(value, kind, factors) else {
                continue;
            };
            let n = count.entry(key.clone()).or_insert(0);
            *n += 1;
            let shown = if *n > 1 { format!("{key} #{n}") } else { key };
            axes.push((w, name.clone(), shown, opts));
        }
    }
    let lens: Vec<usize> = axes.iter().map(|a| a.3.len()).collect();
    grid(&lens, cfg.max_variants)
        .into_iter()
        .enumerate()
        .map(|(id, choice)| {
            let mut s = spec.clone();
            let mut params = Vec::new();
            for ((w, name, shown, opts), c) in axes.iter().zip(&choice) {
                if let Some(slot) = block_mut(&mut s, *w).and_then(|b| b.params.get_mut(name)) {
                    *slot = opts[*c].clone();
                }
                params.push(VariantParam {
                    key: shown.clone(),
                    base: param_text(&opts[0]),
                    value: param_text(&opts[*c]),
                });
            }
            Variant {
                def: def(id, params),
                plan: VariantPlan::Lab(Box::new(s)),
            }
        })
        .collect()
}

fn toml_text(v: &toml::Value) -> String {
    crate::value_text(v)
}

fn lookup<'a>(text: &'a toml::Table, key: &str) -> Option<&'a toml::Value> {
    let mut parts = key.split('.').peekable();
    let mut cur = text;
    while let Some(p) = parts.next() {
        let v = cur.get(p)?;
        if parts.peek().is_none() {
            return Some(v);
        }
        cur = v.as_table()?;
    }
    None
}

/// Las variantes de la confluencia: la base son los valores de `strategy.toml` y `backtest.toml`.
pub fn confluence_variants(
    cfg: &SweepConfig,
    strategy_toml: &str,
    backtest_toml: &str,
) -> Result<Vec<Variant>, String> {
    let parse = |t: &str| toml::from_str::<toml::Table>(t).map_err(|e| e.to_string());
    let (st, bt) = (parse(strategy_toml)?, parse(backtest_toml)?);
    let mut axes = Vec::new();
    for a in &cfg.confluence {
        let table = if a.file == ParamFile::Strategy {
            &st
        } else {
            &bt
        };
        let base = lookup(table, &a.key)
            .ok_or_else(|| format!("{} {}: la clave no existe", a.file.name(), a.key))?;
        let mut opts = vec![base.clone()];
        for v in &a.values {
            if v.type_str() != base.type_str() {
                return Err(format!("{} {}: otro tipo de valor", a.file.name(), a.key));
            }
            if !opts.contains(v) {
                opts.push(v.clone());
            }
        }
        axes.push((a.file, a.key.clone(), opts));
    }
    let lens: Vec<usize> = axes.iter().map(|a| a.2.len()).collect();
    Ok(grid(&lens, cfg.max_variants)
        .into_iter()
        .enumerate()
        .map(|(id, choice)| {
            let mut params = Vec::new();
            let mut overrides = Vec::new();
            for ((file, key, opts), c) in axes.iter().zip(&choice) {
                params.push(VariantParam {
                    key: key.clone(),
                    base: toml_text(&opts[0]),
                    value: toml_text(&opts[*c]),
                });
                if *c != 0 {
                    overrides.push((*file, key.clone(), opts[*c].clone()));
                }
            }
            Variant {
                def: def(id, params),
                plan: VariantPlan::Confluence(overrides),
            }
        })
        .collect())
}

fn def(id: usize, params: Vec<VariantParam>) -> VariantDef {
    let changed: Vec<String> = params
        .iter()
        .filter(|p| p.value != p.base)
        .map(|p| format!("{} {}", p.key, p.value))
        .collect();
    let base = changed.is_empty();
    VariantDef {
        id,
        label: if base {
            "base (tal como vino)".into()
        } else {
            changed.join(" · ")
        },
        base,
        params,
    }
}
