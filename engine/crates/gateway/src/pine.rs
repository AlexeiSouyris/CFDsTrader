//! Script de Pine para TradingView (#944): una **foto** de lo que ya calculó el motor, para pegar
//! en el editor de Pine de la cuenta del dueño. Pine no puede leer datos de afuera, así que los
//! valores van escritos adentro del script, con la fecha de generación (UTC) en el encabezado.
//!
//! `GET /api/v1/pine?instrument=<id>[&timeframe=…][&source=…][&before=<UTC>]` →
//! `contracts/pine_export.v1`. Lee **la misma vista** que `GET /api/v1/liquidity` (mismos
//! parámetros, misma ventana, "tal como se conocía" en `before`) y solo la escribe en Pine:
//!
//! - **Niveles de liquidez** vigentes al cierre de la última vela (intactos y sin vencer), y los
//!   **soportes y resistencias** vigentes (`analysis.layers`): líneas horizontales que cruzan
//!   todo el gráfico (`extend.both`), ancladas por índice de barra, así no dependen de que las
//!   velas de TradingView empiecen a la misma hora que las del motor.
//! - **Pivotes confirmados** y **señales** (doble techo y suelo, sweeps, BOS y CHoCH): etiquetas en
//!   la vela del motor (`xloc.bar_time` = hora de apertura de la vela, en milisegundos UNIX). Solo
//!   existen en 15m con las velas de IG, como el bloque `analysis` de la vista.
//!
//! Funciones de Pine v6 usadas, verificadas contra la documentación oficial de TradingView
//! (tradingview.com/pine-script-docs, 30-11-2026): `indicator(…, overlay, max_lines_count,
//! max_labels_count)` (tope 500 de cada uno), `barstate.islastconfirmedhistory`,
//! `line.new(x1, y1, x2, y2, xloc, extend, color, style, width)`, `label.new(x, y, text, xloc,
//! yloc, color, style, textcolor, size, textalign, tooltip)`, `xloc.bar_time` ("x must be a UNIX
//! time in milliseconds corresponding to the time value of a bar's open"), `extend.both`,
//! `line.style_dashed`/`line.style_dotted`, `label.style_label_up`/`label.style_label_down`,
//! `size.tiny`/`size.small`, `color.new` y los colores `color.*`.
//!
//! No calcula nada: no hay un número en el script que no esté en la vista. Es **solo
//! informativo**: no envía órdenes ni las habilita.

use cfds_backtest::chart_layers::ExportLayers;
use cfds_core::{LiquidityLevel, LiquidityLevelKind, LiquidityLevelState};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{Bars, LiquidityView, timeframe_name};

/// Tope de Pine para `max_lines_count` y `max_labels_count`.
pub const PINE_MAX_DRAWINGS: usize = 500;

/// `[pine]` de `config/gateway.toml`: cuánto entra en un script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PineConfig {
    /// Líneas como mucho (niveles de liquidez + soportes y resistencias).
    pub max_lines: usize,
    /// Etiquetas como mucho (señales + pivotes), sin contar la del encabezado.
    pub max_labels: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawPine {
    max_lines: usize,
    max_labels: usize,
}

impl PineConfig {
    pub(crate) fn from_raw(raw: RawPine) -> Result<Self, String> {
        if !(1..=PINE_MAX_DRAWINGS).contains(&raw.max_lines) {
            return Err(format!("pine.max_lines: de 1 a {PINE_MAX_DRAWINGS}"));
        }
        // Una etiqueta queda para el encabezado en el gráfico.
        if !(1..PINE_MAX_DRAWINGS).contains(&raw.max_labels) {
            return Err(format!("pine.max_labels: de 1 a {}", PINE_MAX_DRAWINGS - 1));
        }
        Ok(Self {
            max_lines: raw.max_lines,
            max_labels: raw.max_labels,
        })
    }
}

/// Cuánto de cada cosa quedó en el script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct PineCounts {
    pub liquidity_levels: usize,
    pub support_resistance: usize,
    pub pivots: usize,
    pub signals: usize,
}

/// `contracts/pine_export.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PineExport {
    pub instrument_id: String,
    pub timeframe: &'static str,
    pub source: &'static str,
    pub generated_at: String,
    pub as_of: Option<String>,
    pub pine_version: u8,
    pub filename: String,
    pub counts: PineCounts,
    /// `true` si quedaron cosas afuera por los topes de `[pine]`.
    pub truncated: bool,
    pub script: String,
}

/// Un número de la vista tal cual, como literal de Pine (sin exponente).
fn num(d: Decimal) -> String {
    d.normalize().to_string()
}

/// Un texto entre comillas dobles de Pine.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn ms(t: DateTime<Utc>) -> i64 {
    t.timestamp_millis()
}

fn level_name(kind: LiquidityLevelKind) -> &'static str {
    match kind {
        LiquidityLevelKind::Eqh => "EQH",
        LiquidityLevelKind::Eql => "EQL",
        LiquidityLevelKind::Pdh => "PDH",
        LiquidityLevelKind::Pdl => "PDL",
        LiquidityLevelKind::Pwh => "PWH",
        LiquidityLevelKind::Pwl => "PWL",
        LiquidityLevelKind::SessionHigh => "Máximo de sesión",
        LiquidityLevelKind::SessionLow => "Mínimo de sesión",
        LiquidityLevelKind::RoundHigh => "Redondo arriba",
        LiquidityLevelKind::RoundLow => "Redondo abajo",
    }
}

/// Vigente al cierre de la última vela: intacto y sin vencer a `as_of`.
fn active(l: &LiquidityLevel, as_of: DateTime<Utc>) -> bool {
    l.state == LiquidityLevelState::Intact
        && l.exists_from <= as_of
        && l.expired_at.is_none_or(|t| t > as_of)
}

/// Una línea horizontal que cruza todo el gráfico, anclada por índice de barra.
fn hline(out: &mut String, price: Decimal, color: &str, style: &str, name: &str) {
    let p = num(price);
    out.push_str(&format!(
        "    line.new(bar_index - 1, {p}, bar_index, {p}, extend = extend.both, color = {color}, style = {style}, width = 1) // {name}\n"
    ));
}

/// Una etiqueta en la vela que abrió en `t`.
fn label(out: &mut String, t: DateTime<Utc>, price: Decimal, text: &str, up: bool, tip: &str) {
    let (style, color) = if up {
        ("label.style_label_up", "color.new(color.teal, 10)")
    } else {
        ("label.style_label_down", "color.new(color.red, 10)")
    };
    out.push_str(&format!(
        "    label.new({}, {}, {}, xloc = xloc.bar_time, color = {color}, style = {style}, textcolor = color.white, size = size.tiny, tooltip = {})\n",
        ms(t),
        num(price),
        quoted(text),
        quoted(tip),
    ));
}

fn utc_text(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%d %H:%M UTC").to_string()
}

/// Una etiqueta pendiente: vela, precio, texto, si va abajo (alcista) y el tooltip.
struct Pending {
    index: usize,
    price: Decimal,
    text: String,
    up: bool,
    tip: String,
}

/// Arma el script con la vista `view` (ya leída, con `generated_at` = ahora).
pub fn pine_export(view: &LiquidityView, cfg: &PineConfig) -> PineExport {
    let tf = timeframe_name(view.timeframe);
    let id = view.instrument_id.to_string();
    let as_of = view
        .as_of
        .as_deref()
        .and_then(|s| s.parse::<DateTime<Utc>>().ok());
    let starts: Vec<DateTime<Utc>> = match &view.candles {
        Bars::Intraday(v) => v.iter().map(|c| c.start).collect(),
        // Las diarias no tienen `analysis`: no hacen falta horas de vela.
        Bars::Daily(_) => Vec::new(),
    };
    let layers: Option<&ExportLayers> = view.analysis.as_ref().and_then(|a| a.layers.as_ref());

    // Líneas: primero los niveles de liquidez, después soportes y resistencias.
    let liq: Vec<&LiquidityLevel> = match as_of {
        Some(t) => view.levels.iter().filter(|l| active(l, t)).collect(),
        None => Vec::new(),
    };
    let sr = layers
        .and_then(|l| l.levels.last())
        .map(|s| s.levels.as_slice())
        .unwrap_or_default();
    let mut lines = String::new();
    let mut counts = PineCounts::default();
    let mut truncated = false;
    for l in &liq {
        if counts.liquidity_levels >= cfg.max_lines {
            truncated = true;
            break;
        }
        let color = if l.kind.is_high() {
            "color.new(color.orange, 0)"
        } else {
            "color.new(color.blue, 0)"
        };
        hline(
            &mut lines,
            l.price,
            color,
            "line.style_dashed",
            level_name(l.kind),
        );
        counts.liquidity_levels += 1;
    }
    for l in sr {
        if counts.liquidity_levels + counts.support_resistance >= cfg.max_lines {
            truncated = true;
            break;
        }
        let color = if l.kind == "resistance" {
            "color.new(color.red, 30)"
        } else {
            "color.new(color.green, 30)"
        };
        let name = if l.kind == "resistance" {
            "Resistencia"
        } else {
            "Soporte"
        };
        hline(&mut lines, l.price, color, "line.style_dotted", name);
        counts.support_resistance += 1;
    }

    // Etiquetas: primero las señales, después los pivotes; de las más nuevas a las más viejas.
    let mut signals: Vec<Pending> = Vec::new();
    let mut pivots: Vec<Pending> = Vec::new();
    if let Some(l) = layers {
        for d in &l.doubles {
            let top = d.kind == "top";
            signals.push(Pending {
                index: d.index,
                price: d.neckline,
                text: if top { "Doble techo" } else { "Doble suelo" }.into(),
                up: !top,
                tip: format!(
                    "Gatillo: el cierre cruza el neckline {}. Señal del motor, no una certeza.",
                    num(d.neckline)
                ),
            });
        }
        for s in &l.sweeps {
            let long = s.side == "long";
            signals.push(Pending {
                index: s.index,
                price: s.level,
                text: if long { "Sweep ↑" } else { "Sweep ↓" }.into(),
                up: long,
                tip: format!(
                    "Barrió el pivote de 1h {} y cerró adentro. Señal del motor, no una certeza.",
                    num(s.level)
                ),
            });
        }
        for b in &l.structure {
            let long = b.side == "long";
            signals.push(Pending {
                index: b.index,
                price: b.level,
                text: format!("{} {}", b.kind.to_uppercase(), if long { "↑" } else { "↓" }),
                up: long,
                tip: format!(
                    "Cierre del otro lado del pivote {}. Señal del motor, no una certeza.",
                    num(b.level)
                ),
            });
        }
        for p in &l.pivots {
            let high = p.kind == "high";
            let tip = match starts.get(p.confirmed_index) {
                Some(t) => format!(
                    "Pivote confirmado al cierre de la vela de {}.",
                    utc_text(*t)
                ),
                None => "Pivote confirmado.".into(),
            };
            pivots.push(Pending {
                index: p.index,
                price: p.price,
                text: if high { "PH" } else { "PL" }.into(),
                up: !high,
                tip,
            });
        }
    }
    signals.sort_by_key(|p| std::cmp::Reverse(p.index));
    pivots.sort_by_key(|p| std::cmp::Reverse(p.index));
    let mut labels = String::new();
    let mut used = 0;
    for (group, is_signal) in [(&signals, true), (&pivots, false)] {
        for p in group {
            let Some(t) = starts.get(p.index) else {
                continue;
            };
            if used >= cfg.max_labels {
                truncated = true;
                break;
            }
            label(&mut labels, *t, p.price, &p.text, p.up, &p.tip);
            used += 1;
            if is_signal {
                counts.signals += 1;
            } else {
                counts.pivots += 1;
            }
        }
    }

    let source = view.source.id;
    let title = format!("CFDsTrader {id} {tf} ({})", view.generated_at);
    let as_of_text = view.as_of.clone().unwrap_or_else(|| "sin velas".into());
    let mut s = String::new();
    s.push_str("//@version=6\n");
    s.push_str("// CFDsTrader: foto de lo que calculó el motor (#944). SOLO INFORMATIVO: no envía órdenes.\n");
    s.push_str(&format!("// Generado (UTC): {}\n", view.generated_at));
    s.push_str(&format!(
        "// Instrumento: {id} · timeframe: {tf} · fuente de velas: {source}\n"
    ));
    s.push_str(&format!("// Última vela cerrada (UTC): {as_of_text}\n"));
    if let Some(f) = &view.fallback {
        s.push_str(&format!(
            "// Fuente automática: {}\n",
            f.note.replace('\n', " ")
        ));
    }
    s.push_str(&format!(
        "// Contenido: {} niveles de liquidez, {} soportes/resistencias, {} pivotes confirmados, {} señales{}.\n",
        counts.liquidity_levels,
        counts.support_resistance,
        counts.pivots,
        counts.signals,
        if truncated { " (recortado por [pine] de config/gateway.toml)" } else { "" },
    ));
    s.push_str(
        "// Pine no lee datos de afuera: los valores están escritos acá y NO se actualizan.\n",
    );
    s.push_str("// Usalo en un gráfico del mismo instrumento y timeframe. Los precios son los de la fuente\n");
    s.push_str("// de arriba: en otro símbolo de TradingView (otro broker, futuros) pueden no coincidir.\n");
    s.push_str(&format!(
        "indicator({}, overlay = true, max_lines_count = {}, max_labels_count = {})\n",
        quoted(&title),
        cfg.max_lines,
        cfg.max_labels + 1,
    ));
    s.push_str("if barstate.islastconfirmedhistory\n");
    s.push_str(&lines);
    s.push_str(&labels);
    // Siempre una salida: la etiqueta con la fecha de la foto, en la última vela del gráfico.
    s.push_str(&format!(
        "    label.new(bar_index, high, {}, color = color.new(color.gray, 20), style = label.style_label_down, textcolor = color.white, size = size.small, tooltip = {})\n",
        quoted(&format!("CFDsTrader · foto del {}", view.generated_at)),
        quoted("Valores fijos del motor; no se actualizan. Solo informativo."),
    ));

    let stamp = view.generated_at.replace([':', '-'], "").replace('.', "_");
    PineExport {
        instrument_id: id.clone(),
        timeframe: tf,
        source,
        generated_at: view.generated_at.clone(),
        as_of: view.as_of.clone(),
        pine_version: 6,
        filename: format!("cfdstrader_{id}_{tf}_{stamp}.pine"),
        counts,
        truncated,
        script: s,
    }
}
