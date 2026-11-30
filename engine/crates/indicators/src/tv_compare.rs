//! Comparación de los indicadores del motor contra una exportación de TradingView (#945).
//!
//! El dueño exporta a mano un CSV con «Exportar datos del gráfico» (`time`, OHLC y una columna por
//! cada `plot` del gráfico; guía en `docs/guides/comparar-con-tradingview.md`). Este módulo es
//! **puro**: lee ese texto, lo alinea por hora UTC con nuestras velas y compara vela por vela.
//! No calcula ningún indicador propio: usa [`sma_values`], [`ema_values`] y [`wilder_atr`], las
//! únicas implementaciones del motor.
//!
//! Separa dos fuentes de diferencia:
//! - **Fórmula**: el indicador del motor calculado sobre el OHLC **de TradingView** contra la
//!   columna de TradingView. Mismas velas, así que toda diferencia es de la fórmula.
//! - **Precios**: el OHLC de TradingView (feed de su broker) contra nuestras velas a la misma hora,
//!   y cuánto mueve eso al indicador (motor sobre nuestras velas contra motor sobre las de TV).
//! - **Total**: motor sobre nuestras velas contra la columna de TradingView (lo que vería alguien
//!   que mira los dos gráficos).
//!
//! Calentamiento: la SMA no tiene memoria y se compara desde su primer valor. EMA y ATR arrastran
//! la semilla del principio de la historia: TradingView siembra en la primera vela de **su**
//! historia y la exportación puede empezar después. Las velas que se saltean **no son un número
//! fijo**: se derivan del período y de la tolerancia (#954). Un suavizado exponencial de factor
//! `α` multiplica la diferencia de semilla por `1 − α` en cada vela, así que, si al primer valor
//! del motor la diferencia relativa es a lo sumo `seed_gap`, después de `k` velas es a lo sumo
//! `seed_gap · (1 − α)^k`. Se compara desde la primera vela en que eso queda debajo de
//! `rel_tolerance` ([`seed_decay_bars`]). EMA: `α = 2 / (N + 1)`; ATR de Wilder: `α = 1 / N`.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use cfds_core::Candle;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::atr::{Hlc, wilder_atr};
use crate::moving_average::{ema_values, sma_values};

/// Parámetros de la comparación: `config/tv_compare.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvCompareConfig {
    /// Diferencia relativa máxima `|motor − TV| / |TV|` para contar una vela como igual.
    pub rel_tolerance: Decimal,
    /// Diferencia relativa máxima supuesta entre la EMA/ATR de TradingView y la semilla del motor
    /// en el primer valor del motor (1 = 100 %). Con la tolerancia, fija cuántas velas se saltean.
    pub seed_gap: Decimal,
    /// Días de velas propias antes de la primera vela de la exportación, para calentar el motor.
    pub history_days: u32,
    /// Alias: nombre de columna de la exportación → indicador (`sma50`, `ema10`, `atr14`).
    pub columns: BTreeMap<String, String>,
}

impl TvCompareConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            rel_tolerance: String,
            seed_gap: String,
            history_days: u32,
            #[serde(default)]
            columns: BTreeMap<String, String>,
        }
        let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
        let rel_tolerance = Decimal::from_str(&f.rel_tolerance)
            .map_err(|e| format!("rel_tolerance no es un decimal: {e}"))?;
        if rel_tolerance.is_sign_negative() || rel_tolerance.is_zero() {
            return Err("rel_tolerance tiene que ser mayor que 0".into());
        }
        let seed_gap = Decimal::from_str(&f.seed_gap)
            .map_err(|e| format!("seed_gap no es un decimal: {e}"))?;
        if seed_gap.is_sign_negative() {
            return Err("seed_gap no puede ser negativo".into());
        }
        for (column, target) in &f.columns {
            if IndicatorKind::parse(target).is_none() {
                return Err(format!(
                    "columns.{column} = {target:?}: tiene que ser smaN, emaN o atrN con N > 0"
                ));
            }
        }
        Ok(Self {
            rel_tolerance,
            seed_gap,
            history_days: f.history_days,
            columns: f.columns,
        })
    }
}

/// Menor `k` con `seed_gap · (1 − α)^k ≤ rel_tolerance`: las velas que tarda un suavizado
/// exponencial de factor `α` (0 < α ≤ 1) en achicar una diferencia de semilla relativa
/// `seed_gap` por debajo de la tolerancia (#954). Aritmética decimal exacta salvo el redondeo de
/// `rust_decimal` en la vigésimo octava cifra.
pub fn seed_decay_bars(alpha: Decimal, seed_gap: Decimal, rel_tolerance: Decimal) -> usize {
    assert!(
        alpha > Decimal::ZERO && alpha <= Decimal::ONE,
        "α tiene que estar en (0, 1]"
    );
    let decay = Decimal::ONE - alpha;
    let (mut gap, mut k) = (seed_gap, 0);
    while gap > rel_tolerance {
        gap *= decay;
        k += 1;
    }
    k
}

/// Qué indicador del motor corresponde a una columna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndicatorKind {
    Sma(usize),
    Ema(usize),
    Atr(usize),
}

impl IndicatorKind {
    /// `sma50`, `EMA 10`, `atr_14`… (sin distinguir mayúsculas; espacios y `_` se ignoran).
    pub fn parse(name: &str) -> Option<Self> {
        let norm: String = name
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '(' && *c != ')')
            .collect::<String>()
            .to_lowercase();
        let (prefix, digits) = norm.split_at_checked(3)?;
        let period: usize = digits.parse().ok().filter(|p| *p > 0)?;
        match prefix {
            "sma" => Some(Self::Sma(period)),
            "ema" => Some(Self::Ema(period)),
            "atr" => Some(Self::Atr(period)),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Sma(n) => format!("SMA({n})"),
            Self::Ema(n) => format!("EMA({n})"),
            Self::Atr(n) => format!("ATR({n})"),
        }
    }

    /// Factor de suavizado: EMA `2 / (N + 1)` (`ta.ema`), ATR `1 / N` (RMA de Wilder, `ta.atr`).
    /// La SMA no tiene memoria: `None`.
    pub fn smoothing_alpha(self) -> Option<Decimal> {
        match self {
            Self::Sma(_) => None,
            Self::Ema(n) => Some(Decimal::TWO / Decimal::from(n + 1)),
            Self::Atr(n) => Some(Decimal::ONE / Decimal::from(n)),
        }
    }

    /// Velas que se saltean **después** del primer valor del motor (`n − 1`) para que la
    /// diferencia de semilla quede debajo de la tolerancia. SMA: 0.
    pub fn seed_warmup(self, rel_tolerance: Decimal, seed_gap: Decimal) -> usize {
        self.smoothing_alpha()
            .map_or(0, |a| seed_decay_bars(a, seed_gap, rel_tolerance))
    }

    /// Índice desde el que se compara, en velas de la serie: el primer valor del motor (`n − 1`)
    /// más [`Self::seed_warmup`].
    pub fn first_compared(self, rel_tolerance: Decimal, seed_gap: Decimal) -> usize {
        let (Self::Sma(n) | Self::Ema(n) | Self::Atr(n)) = self;
        n - 1 + self.seed_warmup(rel_tolerance, seed_gap)
    }

    /// El indicador del motor sobre una serie de velas.
    fn compute<T: Hlc>(self, bars: &[T]) -> Vec<Option<Decimal>> {
        let closes: Vec<Decimal> = bars.iter().map(Hlc::close).collect();
        match self {
            Self::Sma(n) => sma_values(&closes, n),
            Self::Ema(n) => ema_values(&closes, n),
            Self::Atr(n) => wilder_atr(bars, n),
        }
    }
}

/// Una vela de la exportación de TradingView.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvBar {
    /// Apertura de la vela, en UTC.
    pub time: DateTime<Utc>,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    /// Un valor por [`TvExport::indicators`] (`None` si TradingView no tiene valor).
    pub values: Vec<Option<Decimal>>,
}

impl Hlc for TvBar {
    fn high(&self) -> Decimal {
        self.high
    }
    fn low(&self) -> Decimal {
        self.low
    }
    fn close(&self) -> Decimal {
        self.close
    }
}

/// Una columna de indicador de la exportación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvColumn {
    pub name: String,
    pub kind: IndicatorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvExport {
    pub indicators: Vec<TvColumn>,
    /// Columnas que no son OHLC ni un indicador conocido (volumen, RSI…): no se comparan.
    pub ignored: Vec<String>,
    /// En orden de hora, sin repetidas.
    pub bars: Vec<TvBar>,
}

fn clean(field: &str) -> &str {
    field.trim().trim_matches('"').trim()
}

/// Hora de la columna `time`: segundos UNIX (milisegundos si tiene 13 dígitos o más) o ISO 8601
/// **con** zona (`2026-11-03T14:00:00Z`, `…+01:00`). Una hora sin zona se rechaza: no se sabe si
/// es UTC o la zona del gráfico.
pub fn parse_tv_time(text: &str) -> Result<DateTime<Utc>, String> {
    let t = clean(text);
    if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = t.parse().map_err(|_| format!("hora fuera de rango: {t}"))?;
        let dt = if t.len() >= 13 {
            DateTime::from_timestamp_millis(n)
        } else {
            DateTime::from_timestamp(n, 0)
        };
        return dt.ok_or_else(|| format!("hora fuera de rango: {t}"));
    }
    DateTime::parse_from_rfc3339(t)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| {
            format!(
                "hora {t:?}: tiene que ser UNIX o ISO 8601 con zona (ej. 2026-11-03T14:00:00Z); \
                 exportá con formato de hora UNIX"
            )
        })
}

fn parse_value(text: &str) -> Result<Option<Decimal>, String> {
    let v = clean(text);
    if v.is_empty() || v.eq_ignore_ascii_case("nan") {
        return Ok(None);
    }
    Decimal::from_str(v)
        .or_else(|_| Decimal::from_scientific(v))
        .map(Some)
        .map_err(|_| format!("valor no numérico: {v:?}"))
}

/// Lee el CSV de «Exportar datos del gráfico». Las líneas que empiezan con `#` se ignoran (así se
/// rotulan los fixtures sintéticos; TradingView no las escribe).
pub fn parse_tv_csv(text: &str, cfg: &TvCompareConfig) -> Result<TvExport, String> {
    let mut lines = text
        .lines()
        .map(|l| l.trim_start_matches('\u{feff}'))
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    let header: Vec<String> = lines
        .next()
        .ok_or("el CSV está vacío")?
        .split(',')
        .map(|h| clean(h).to_owned())
        .collect();
    let find = |name: &str| header.iter().position(|h| h.eq_ignore_ascii_case(name));
    let col = |name: &str| find(name).ok_or_else(|| format!("falta la columna {name:?}"));
    let (ti, oi, hi, li, ci) = (
        col("time")?,
        col("open")?,
        col("high")?,
        col("low")?,
        col("close")?,
    );
    let mut indicators = Vec::new();
    let mut idx = Vec::new();
    let mut ignored = Vec::new();
    for (k, name) in header.iter().enumerate() {
        if [ti, oi, hi, li, ci].contains(&k) {
            continue;
        }
        let kind = cfg
            .columns
            .get(name)
            .and_then(|t| IndicatorKind::parse(t))
            .or_else(|| IndicatorKind::parse(name));
        match kind {
            Some(kind) => {
                indicators.push(TvColumn {
                    name: name.clone(),
                    kind,
                });
                idx.push(k);
            }
            None => ignored.push(name.clone()),
        }
    }
    let mut bars: Vec<TvBar> = Vec::new();
    for (n, line) in lines.enumerate() {
        let f: Vec<&str> = line.split(',').collect();
        let at = |k: usize| f.get(k).copied().unwrap_or("");
        let row = n + 2;
        let price = |k: usize| -> Result<Decimal, String> {
            parse_value(at(k))
                .and_then(|v| v.ok_or_else(|| "precio vacío".to_owned()))
                .map_err(|e| format!("fila {row}, columna {:?}: {e}", header[k]))
        };
        let time = parse_tv_time(at(ti)).map_err(|e| format!("fila {row}: {e}"))?;
        if let Some(prev) = bars.last()
            && time <= prev.time
        {
            return Err(format!(
                "fila {row}: la hora {time} no es posterior a la anterior ({})",
                prev.time
            ));
        }
        let values = idx
            .iter()
            .map(|&k| parse_value(at(k)).map_err(|e| format!("fila {row}: {e}")))
            .collect::<Result<_, _>>()?;
        bars.push(TvBar {
            time,
            open: price(oi)?,
            high: price(hi)?,
            low: price(li)?,
            close: price(ci)?,
            values,
        });
    }
    if bars.is_empty() {
        return Err("el CSV no tiene velas".into());
    }
    Ok(TvExport {
        indicators,
        ignored,
        bars,
    })
}

/// Primera vela que pasa la tolerancia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub time: DateTime<Utc>,
    pub engine: Decimal,
    pub reference: Decimal,
    pub rel_diff: Decimal,
}

/// Diferencias de una serie contra otra, desde que termina el calentamiento.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffStats {
    /// Velas con valor en los dos lados que se compararon.
    pub compared: usize,
    /// Velas salteadas por calentamiento.
    pub skipped_warmup: usize,
    /// Velas pasado el calentamiento con valor en un solo lado.
    pub one_sided: usize,
    pub max_abs: Decimal,
    pub mean_abs: Decimal,
    pub max_rel: Decimal,
    /// Velas con diferencia relativa mayor que la tolerancia.
    pub mismatches: usize,
    pub first_mismatch: Option<Mismatch>,
}

impl DiffStats {
    /// Coinciden: algo se comparó y nada pasó la tolerancia ni quedó de un solo lado.
    pub fn passes(&self) -> bool {
        self.compared > 0 && self.mismatches == 0 && self.one_sided == 0
    }
}

fn rel_diff(a: Decimal, b: Decimal) -> Decimal {
    let d = (a - b).abs();
    if b.is_zero() {
        if d.is_zero() {
            Decimal::ZERO
        } else {
            Decimal::MAX
        }
    } else {
        d / b.abs()
    }
}

/// `pairs`: (hora, motor, referencia, ¿en calentamiento?).
fn diff_stats(
    pairs: impl Iterator<Item = (DateTime<Utc>, Option<Decimal>, Option<Decimal>, bool)>,
    tol: Decimal,
) -> DiffStats {
    let mut s = DiffStats::default();
    let mut sum = Decimal::ZERO;
    for (time, a, b, warmup) in pairs {
        if warmup {
            s.skipped_warmup += 1;
            continue;
        }
        let (a, b) = match (a, b) {
            (Some(a), Some(b)) => (a, b),
            (None, None) => continue,
            _ => {
                s.one_sided += 1;
                continue;
            }
        };
        let abs = (a - b).abs();
        let rel = rel_diff(a, b);
        s.compared += 1;
        sum += abs;
        s.max_abs = s.max_abs.max(abs);
        s.max_rel = s.max_rel.max(rel);
        if rel > tol {
            s.mismatches += 1;
            if s.first_mismatch.is_none() {
                s.first_mismatch = Some(Mismatch {
                    time,
                    engine: a,
                    reference: b,
                    rel_diff: rel,
                });
            }
        }
    }
    if s.compared > 0 {
        s.mean_abs = sum / Decimal::from(s.compared);
    }
    s
}

/// Diferencia de un campo de precio (TradingView − nuestro).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldDiff {
    pub max_abs: Decimal,
    pub mean_abs: Decimal,
    /// Media con signo: un desvío fijo (otro precio de referencia, bid contra medio) se ve acá.
    pub mean_signed: Decimal,
    /// Velas con el campo idéntico.
    pub identical: usize,
}

/// OHLC de TradingView contra nuestras velas a la misma hora de apertura.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedStats {
    pub matched: usize,
    /// Velas que tiene TradingView y nosotros no (dentro del rango de la exportación).
    pub only_tv: usize,
    /// Velas nuestras dentro del rango de la exportación que TradingView no tiene.
    pub only_ours: usize,
    /// Apertura, máximo, mínimo y cierre.
    pub fields: [FieldDiff; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndicatorReport {
    pub column: TvColumn,
    /// Motor sobre el OHLC de TradingView contra la columna de TradingView.
    pub formula: DiffStats,
    /// Motor sobre nuestras velas contra motor sobre las de TradingView (efecto del feed).
    pub feed_effect: Option<DiffStats>,
    /// Motor sobre nuestras velas contra la columna de TradingView.
    pub total: Option<DiffStats>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvReport {
    pub bars: usize,
    pub first: DateTime<Utc>,
    pub last: DateTime<Utc>,
    pub rel_tolerance: Decimal,
    pub seed_gap: Decimal,
    pub ignored: Vec<String>,
    pub feed: Option<FeedStats>,
    pub indicators: Vec<IndicatorReport>,
}

/// Compara la exportación contra el motor. `ours`: nuestras velas del mismo instrumento y
/// timeframe, en orden, con historia **antes** de la exportación para calentar (puede faltar:
/// entonces solo se mide la fórmula).
pub fn compare(export: &TvExport, ours: Option<&[Candle]>, cfg: &TvCompareConfig) -> TvReport {
    let bars = &export.bars;
    let tol = cfg.rel_tolerance;
    let (first, last) = (bars[0].time, bars[bars.len() - 1].time);
    let ours_at: Option<HashMap<DateTime<Utc>, usize>> =
        ours.map(|o| o.iter().enumerate().map(|(i, c)| (c.start, i)).collect());

    let feed = ours.zip(ours_at.as_ref()).map(|(ours, at)| {
        let mut f = FeedStats::default();
        let mut sums = [(Decimal::ZERO, Decimal::ZERO); 4];
        for b in bars {
            let Some(&j) = at.get(&b.time) else {
                f.only_tv += 1;
                continue;
            };
            let c = &ours[j];
            f.matched += 1;
            let pairs = [
                (b.open, c.open),
                (b.high, c.high),
                (b.low, c.low),
                (b.close, c.close),
            ];
            for (k, (tv, mine)) in pairs.into_iter().enumerate() {
                let d = tv - mine;
                let fd = &mut f.fields[k];
                fd.max_abs = fd.max_abs.max(d.abs());
                sums[k].0 += d.abs();
                sums[k].1 += d;
                if d.is_zero() {
                    fd.identical += 1;
                }
            }
        }
        let tv_times: std::collections::HashSet<_> = bars.iter().map(|b| b.time).collect();
        f.only_ours = ours
            .iter()
            .filter(|c| c.start >= first && c.start <= last && !tv_times.contains(&c.start))
            .count();
        if f.matched > 0 {
            let n = Decimal::from(f.matched);
            for (fd, (abs, signed)) in f.fields.iter_mut().zip(sums) {
                fd.mean_abs = abs / n;
                fd.mean_signed = signed / n;
            }
        }
        f
    });

    let indicators = export
        .indicators
        .iter()
        .enumerate()
        .map(|(k, column)| {
            let kind = column.kind;
            let from = kind.first_compared(tol, cfg.seed_gap);
            let on_tv = kind.compute(bars);
            let formula = diff_stats(
                bars.iter()
                    .enumerate()
                    .map(|(i, b)| (b.time, on_tv[i], b.values[k], i < from)),
                tol,
            );
            let (feed_effect, total) = match ours.zip(ours_at.as_ref()) {
                Some((ours, at)) => {
                    let on_ours = kind.compute(ours);
                    let matched = || {
                        bars.iter().enumerate().filter_map(|(i, b)| {
                            // Calentamiento de los dos lados: el de la exportación y el de
                            // nuestra serie, que puede empezar después.
                            at.get(&b.time)
                                .map(|&j| (i, b, on_ours[j], i < from || j < from))
                        })
                    };
                    let effect = diff_stats(
                        matched().map(|(i, b, mine, w)| (b.time, mine, on_tv[i], w)),
                        tol,
                    );
                    let total = diff_stats(
                        matched().map(|(_, b, mine, w)| (b.time, mine, b.values[k], w)),
                        tol,
                    );
                    (Some(effect), Some(total))
                }
                None => (None, None),
            };
            IndicatorReport {
                column: column.clone(),
                formula,
                feed_effect,
                total,
            }
        })
        .collect();

    TvReport {
        bars: bars.len(),
        first,
        last,
        rel_tolerance: tol,
        seed_gap: cfg.seed_gap,
        ignored: export.ignored.clone(),
        feed,
        indicators,
    }
}

fn fmt(d: Decimal) -> String {
    if d == Decimal::MAX {
        return "∞".into();
    }
    d.round_sf(6).unwrap_or(d).normalize().to_string()
}

fn stats_row(name: &str, s: &DiffStats) -> String {
    let first = s.first_mismatch.as_ref().map_or("—".to_owned(), |m| {
        format!(
            "{} (motor {}, ref. {}, rel. {})",
            m.time.format("%Y-%m-%d %H:%M UTC"),
            fmt(m.engine),
            fmt(m.reference),
            fmt(m.rel_diff)
        )
    });
    format!(
        "| {name} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        if s.compared == 0 {
            "**sin velas para comparar**"
        } else if s.passes() {
            "coincide"
        } else {
            "**difiere**"
        },
        s.compared,
        s.skipped_warmup,
        s.one_sided,
        fmt(s.max_abs),
        fmt(s.mean_abs),
        fmt(s.max_rel),
        s.mismatches,
        first
    )
}

impl TvReport {
    /// La fórmula del motor coincide con TradingView en todas las columnas comparadas.
    pub fn formulas_match(&self) -> bool {
        !self.indicators.is_empty() && self.indicators.iter().all(|r| r.formula.passes())
    }

    /// Informe en Markdown (sin precios de la exportación: solo diferencias y horas).
    pub fn to_markdown(&self, title: &str) -> String {
        let warmups: Vec<String> = self
            .indicators
            .iter()
            .map(|r| {
                let k = r.column.kind;
                format!(
                    "{} desde la vela {}",
                    k.label(),
                    k.first_compared(self.rel_tolerance, self.seed_gap)
                )
            })
            .collect();
        let mut out = format!(
            "# {title}\n\n\
             - Velas de la exportación: {} (de {} a {})\n\
             - Tolerancia relativa: {}. Calentamiento derivado del período, la tolerancia y una \
             diferencia de semilla de hasta {} (`seed_gap`): {}\n",
            self.bars,
            self.first.format("%Y-%m-%d %H:%M UTC"),
            self.last.format("%Y-%m-%d %H:%M UTC"),
            fmt(self.rel_tolerance),
            fmt(self.seed_gap),
            warmups.join("; "),
        );
        if !self.ignored.is_empty() {
            out += &format!(
                "- Columnas no comparadas (no son SMA, EMA ni ATR del motor): {}\n",
                self.ignored.join(", ")
            );
        }
        out += "\n## 1. Fórmula: motor sobre el OHLC de TradingView contra TradingView\n\n\
                Mismas velas en los dos lados: una diferencia acá es de la fórmula.\n\n";
        out += HEADER;
        for r in &self.indicators {
            out += &stats_row(
                &format!("{} `{}`", r.column.kind.label(), r.column.name),
                &r.formula,
            );
        }
        out += &format!(
            "\nVeredicto de fórmulas: **{}**\n",
            if self.formulas_match() {
                "coinciden"
            } else if self.indicators.iter().any(|r| r.formula.compared == 0) {
                "incompleto: alguna columna no tiene velas después del calentamiento (exportá más \
                 historia)"
            } else {
                "hay diferencias (ver tabla)"
            }
        );
        let Some(feed) = &self.feed else {
            out += "\n## 2. Precios\n\nNo se compararon: faltan nuestras velas \
                    (`--instrument` y `--timeframe`).\n";
            return out;
        };
        out += &format!(
            "\n## 2. Precios: OHLC de TradingView contra nuestras velas\n\n\
             El feed del broker de TradingView no es el de IG: estas diferencias son esperables y \
             no son errores del motor.\n\n\
             - Velas con la misma hora de apertura: {}. Solo en TradingView: {}. Solo nuestras: {}\n\n\
             | Campo | Idénticas | Dif. máx. | Dif. media | Media con signo (TV − nuestro) |\n\
             |---|---|---|---|---|\n",
            feed.matched, feed.only_tv, feed.only_ours
        );
        for (name, fd) in ["apertura", "máximo", "mínimo", "cierre"]
            .iter()
            .zip(&feed.fields)
        {
            out += &format!(
                "| {name} | {} | {} | {} | {} |\n",
                fd.identical,
                fmt(fd.max_abs),
                fmt(fd.mean_abs),
                fmt(fd.mean_signed)
            );
        }
        out += "\n### Efecto del feed en el indicador: motor sobre nuestras velas contra motor \
                sobre las de TradingView\n\n";
        out += HEADER;
        for r in &self.indicators {
            if let Some(s) = &r.feed_effect {
                out += &stats_row(&format!("{} `{}`", r.column.kind.label(), r.column.name), s);
            }
        }
        out += "\n## 3. Total: motor sobre nuestras velas contra TradingView\n\n\
                Lo que se ve al poner los dos gráficos lado a lado (fórmula + precios).\n\n";
        out += HEADER;
        for r in &self.indicators {
            if let Some(s) = &r.total {
                out += &stats_row(&format!("{} `{}`", r.column.kind.label(), r.column.name), s);
            }
        }
        out
    }
}

const HEADER: &str = "| Indicador | Resultado | Comparadas | Calentamiento salteado | Un solo lado | \
Dif. máx. | Dif. media | Dif. rel. máx. | Fuera de tolerancia | Primera fuera de tolerancia |\n\
|---|---|---|---|---|---|---|---|---|---|\n";

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    fn cfg() -> TvCompareConfig {
        TvCompareConfig::from_toml(include_str!("../../../../config/tv_compare.toml")).unwrap()
    }

    #[test]
    fn the_repo_config_loads() {
        let c = cfg();
        assert!(c.rel_tolerance > Decimal::ZERO);
    }

    #[test]
    fn rejects_bad_config() {
        let base = "rel_tolerance = \"0.000001\"\nseed_gap = \"1\"\nhistory_days = 120\n";
        assert!(TvCompareConfig::from_toml(base).is_ok());
        assert!(TvCompareConfig::from_toml(&base.replace("0.000001", "0")).is_err());
        assert!(TvCompareConfig::from_toml(&base.replace("0.000001", "x")).is_err());
        assert!(TvCompareConfig::from_toml(&base.replace("\"1\"", "\"-1\"")).is_err());
        // El número fijo de velas de antes (#945) ya no existe: se deriva (#954).
        assert!(TvCompareConfig::from_toml(&format!("{base}warmup_bars = 400\n")).is_err());
        let alias = format!("{base}[columns]\nEMA = \"rsi14\"\n");
        assert!(TvCompareConfig::from_toml(&alias).is_err());
        assert!(TvCompareConfig::from_toml(&format!("{base}otra = 1\n")).is_err());
    }

    /// La cota de #954: `k` es el **menor** número de velas con `seed_gap · (1 − α)^k ≤ tol`.
    #[test]
    fn seed_warmup_is_the_smallest_k_under_the_tolerance() {
        let tol = dec!(0.000001);
        for (kind, k) in [
            (IndicatorKind::Ema(10), 69),
            (IndicatorKind::Ema(365), 2522),
            (IndicatorKind::Atr(14), 187),
        ] {
            assert_eq!(kind.seed_warmup(tol, Decimal::ONE), k, "{kind:?}");
            let decay = Decimal::ONE - kind.smoothing_alpha().unwrap();
            let pow = |e: usize| (0..e).fold(Decimal::ONE, |p, _| p * decay);
            assert!(pow(k) <= tol && pow(k - 1) > tol, "{kind:?}");
        }
        // Las 400 velas fijas de antes dejaban en la EMA(365) ~11 % de la diferencia de semilla.
        let decay = Decimal::ONE - IndicatorKind::Ema(365).smoothing_alpha().unwrap();
        let at_400 = (0..400).fold(Decimal::ONE, |p, _| p * decay);
        assert!(at_400 > dec!(0.1) && at_400 < dec!(0.12));
        assert_eq!(
            IndicatorKind::Ema(365).first_compared(tol, Decimal::ONE),
            364 + 2522
        );
        // Sin memoria o sin diferencia de semilla, no se saltea nada después del primer valor.
        assert_eq!(IndicatorKind::Sma(50).first_compared(tol, Decimal::ONE), 49);
        assert_eq!(IndicatorKind::Ema(365).seed_warmup(tol, Decimal::ZERO), 0);
        // Más tolerancia o menos diferencia de semilla: menos velas.
        assert!(
            IndicatorKind::Ema(365).seed_warmup(dec!(0.0001), Decimal::ONE)
                < IndicatorKind::Ema(365).seed_warmup(tol, Decimal::ONE)
        );
        assert_eq!(seed_decay_bars(Decimal::ONE, Decimal::ONE, tol), 1);
    }

    #[test]
    fn parses_column_names() {
        assert_eq!(IndicatorKind::parse("sma50"), Some(IndicatorKind::Sma(50)));
        assert_eq!(IndicatorKind::parse("EMA 10"), Some(IndicatorKind::Ema(10)));
        assert_eq!(IndicatorKind::parse("atr_14"), Some(IndicatorKind::Atr(14)));
        assert_eq!(
            IndicatorKind::parse("ATR(14)"),
            Some(IndicatorKind::Atr(14))
        );
        assert_eq!(IndicatorKind::parse("ema0"), None);
        assert_eq!(IndicatorKind::parse("rsi14"), None);
        assert_eq!(IndicatorKind::parse("EMA"), None);
        assert_eq!(IndicatorKind::parse("Volume"), None);
        assert_eq!(IndicatorKind::parse("é"), None);
    }

    #[test]
    fn parses_unix_and_iso_times_in_utc() {
        let want: DateTime<Utc> = "2026-11-03T14:00:00Z".parse().unwrap();
        assert_eq!(parse_tv_time("1793714400").unwrap(), want);
        assert_eq!(parse_tv_time("1793714400000").unwrap(), want);
        assert_eq!(parse_tv_time("\"2026-11-03T14:00:00Z\"").unwrap(), want);
        assert_eq!(parse_tv_time("2026-11-03T15:00:00+01:00").unwrap(), want);
        // Sin zona: ambiguo, se rechaza.
        assert!(parse_tv_time("2026-11-03 14:00:00").is_err());
        assert!(parse_tv_time("").is_err());
    }

    const CSV: &str = "time,open,high,low,close,Volume,EMA,sma2\n\
        1793714400,10,11,9,10,5,,\n\
        1793718000,10,12,10,11,5,,10.5\n\
        1793721600,11,13,11,12,5,11.5,11.5\n";

    #[test]
    fn aliases_from_config_and_ignored_columns() {
        let mut c = cfg();
        c.columns.insert("EMA".into(), "ema2".into());
        let e = parse_tv_csv(CSV, &c).unwrap();
        assert_eq!(e.bars.len(), 3);
        assert_eq!(e.ignored, vec!["Volume".to_owned()]);
        assert_eq!(e.indicators[0].kind, IndicatorKind::Ema(2));
        assert_eq!(e.indicators[1].kind, IndicatorKind::Sma(2));
        assert_eq!(e.bars[2].values, vec![Some(dec!(11.5)), Some(dec!(11.5))]);
        // Sin alias, "EMA" no dice el período: no se compara.
        let e = parse_tv_csv(CSV, &cfg()).unwrap();
        assert_eq!(e.ignored, vec!["Volume".to_owned(), "EMA".to_owned()]);
    }

    #[test]
    fn rejects_broken_exports() {
        let c = cfg();
        assert!(parse_tv_csv("", &c).is_err());
        assert!(parse_tv_csv("time,open,high,low\n1,1,1,1\n", &c).is_err());
        assert!(parse_tv_csv("time,open,high,low,close\n", &c).is_err());
        // Horas repetidas o desordenadas.
        let dup = "time,open,high,low,close\n100,1,1,1,1\n100,1,1,1,1\n";
        assert!(parse_tv_csv(dup, &c).is_err());
        // Precio vacío o no numérico.
        assert!(parse_tv_csv("time,open,high,low,close\n100,1,,1,1\n", &c).is_err());
        assert!(parse_tv_csv("time,open,high,low,close,sma2\n100,1,1,1,1,abc\n", &c).is_err());
    }

    #[test]
    fn diff_stats_counts_warmup_one_sided_and_first_mismatch() {
        let t = |h: i64| DateTime::from_timestamp(h * 3600, 0).unwrap();
        let pairs = vec![
            (t(0), Some(dec!(1)), Some(dec!(5)), true),
            (t(1), Some(dec!(10)), Some(dec!(10)), false),
            (t(2), Some(dec!(10)), None, false),
            (t(3), Some(dec!(11)), Some(dec!(10)), false),
            (t(4), Some(dec!(10)), Some(dec!(12)), false),
            (t(5), None, None, false),
        ];
        let s = diff_stats(pairs.into_iter(), dec!(0.01));
        assert_eq!(s.skipped_warmup, 1);
        assert_eq!(s.compared, 3);
        assert_eq!(s.one_sided, 1);
        assert_eq!(s.mismatches, 2);
        assert_eq!(s.max_abs, dec!(2));
        assert_eq!(s.mean_abs, dec!(1));
        let m = s.first_mismatch.unwrap();
        assert_eq!((m.time, m.rel_diff), (t(3), dec!(0.1)));
        assert!(!DiffStats::default().passes());
    }
}
