//! La prueba R016 para la lección 10.5 (#925): tendencia de 12 meses (familia A de la ronda 2) en
//! US500, US100 y US30 frente a comprar y mantener, mes por mes, en EUR. Los retornos son los que
//! guardó la corrida en `docs/analysis/2026-11-ronda2-retornos-eur.csv` (leído al compilar): acá
//! no se vuelve a correr nada. Se arma la cartera de igual peso (el promedio de los tres, como en
//! R016) y el crecimiento acumulado de cada serie, con decimales exactos.

use rust_decimal::Decimal;
use serde::Serialize;

/// Familias del CSV que se muestran: la tendencia y la referencia.
const TREND: &str = "A";
const HOLD: &str = "comprar_y_mantener";
/// Id de la cartera de igual peso en la respuesta.
pub const PORTFOLIO: &str = "cartera";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrendMonth {
    /// AAAA-MM.
    pub month: String,
    /// Retornos del mes (fracción) y crecimiento acumulado hasta ese mes (Π(1 + r) − 1).
    pub trend: String,
    pub trend_stressed: String,
    pub hold: String,
    pub trend_cum: String,
    pub trend_stressed_cum: String,
    pub hold_cum: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrendSeries {
    /// Instrumento, o `cartera`.
    pub id: String,
    /// Retorno medio por mes de cada serie (fracción).
    pub trend_mean: String,
    pub trend_stressed_mean: String,
    pub hold_mean: String,
    pub months: Vec<TrendMonth>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrendReport {
    /// La fila del registro de resultados y el CSV de donde salen los números.
    pub result_id: &'static str,
    pub source: &'static str,
    pub currency: &'static str,
    pub series: Vec<TrendSeries>,
}

#[derive(Clone, Copy)]
struct Row {
    trend: Option<Decimal>,
    stressed: Option<Decimal>,
    hold: Option<Decimal>,
}

fn dec(d: Decimal) -> String {
    d.round_dp(8).normalize().to_string()
}

fn series(id: &str, rows: &[(String, Decimal, Decimal, Decimal)]) -> TrendSeries {
    let n = Decimal::from(rows.len().max(1));
    let (mut a, mut s, mut h) = (Decimal::ONE, Decimal::ONE, Decimal::ONE);
    let (mut sa, mut ss, mut sh) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    let months = rows
        .iter()
        .map(|(m, t, st, ho)| {
            a *= Decimal::ONE + t;
            s *= Decimal::ONE + st;
            h *= Decimal::ONE + ho;
            sa += t;
            ss += st;
            sh += ho;
            TrendMonth {
                month: m.clone(),
                trend: dec(*t),
                trend_stressed: dec(*st),
                hold: dec(*ho),
                trend_cum: dec(a - Decimal::ONE),
                trend_stressed_cum: dec(s - Decimal::ONE),
                hold_cum: dec(h - Decimal::ONE),
            }
        })
        .collect();
    TrendSeries {
        id: id.to_owned(),
        trend_mean: dec(sa / n),
        trend_stressed_mean: dec(ss / n),
        hold_mean: dec(sh / n),
        months,
    }
}

/// Lee el CSV (`familia,instrumento,mes,retorno,retorno_costos_estresados`). Los instrumentos son
/// los de la familia A, en el orden del CSV. Cada uno entra con los meses que tienen las tres
/// series; la cartera, con los meses que tienen a todos.
pub fn trend_report(csv: &str) -> Result<TrendReport, String> {
    use std::collections::BTreeMap;
    let mut by: BTreeMap<(String, String), Row> = BTreeMap::new();
    let mut instruments: Vec<String> = Vec::new();
    let mut lines = csv.lines();
    if lines.next().map(str::trim)
        != Some("familia,instrumento,mes,retorno,retorno_costos_estresados")
    {
        return Err("el CSV de la ronda 2 no tiene el encabezado esperado".into());
    }
    let num = |s: &str| -> Result<Option<Decimal>, String> {
        if s.is_empty() {
            return Ok(None);
        }
        s.parse::<Decimal>()
            .map(Some)
            .map_err(|e| format!("número {s:?}: {e}"))
    };
    for l in lines.filter(|l| !l.trim().is_empty()) {
        let c: Vec<&str> = l.trim().split(',').collect();
        let [fam, inst, month, r, rs] = c.as_slice() else {
            return Err(format!("fila con {} columnas: {l}", c.len()));
        };
        if *fam != TREND && *fam != HOLD {
            continue;
        }
        if *fam == TREND && !instruments.iter().any(|i| i == inst) {
            instruments.push((*inst).to_owned());
        }
        let e = by
            .entry(((*inst).to_owned(), (*month).to_owned()))
            .or_insert(Row {
                trend: None,
                stressed: None,
                hold: None,
            });
        if *fam == TREND {
            e.trend = num(r)?;
            e.stressed = num(rs)?;
        } else {
            e.hold = num(r)?;
        }
    }
    let full = |inst: &str| -> Vec<(String, Decimal, Decimal, Decimal)> {
        by.iter()
            .filter(|((i, _), _)| i == inst)
            .filter_map(|((_, m), r)| Some((m.clone(), r.trend?, r.stressed?, r.hold?)))
            .collect()
    };
    let per: Vec<_> = instruments.iter().map(|i| (i.as_str(), full(i))).collect();
    if per.is_empty() || per.iter().any(|(_, rows)| rows.is_empty()) {
        return Err("el CSV de la ronda 2 no tiene meses de algún instrumento".into());
    }
    let k = Decimal::from(instruments.len());
    let mut port = Vec::new();
    for (m, ..) in &per[0].1 {
        let mut sum = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        let mut all = true;
        for (_, rows) in &per {
            match rows.iter().find(|r| &r.0 == m) {
                Some(r) => {
                    sum.0 += r.1;
                    sum.1 += r.2;
                    sum.2 += r.3;
                }
                None => all = false,
            }
        }
        if all {
            port.push((m.clone(), sum.0 / k, sum.1 / k, sum.2 / k));
        }
    }
    let mut out = vec![series(PORTFOLIO, &port)];
    out.extend(per.iter().map(|(i, rows)| series(i, rows)));
    Ok(TrendReport {
        result_id: "R016",
        source: "docs/analysis/2026-11-ronda2-retornos-eur.csv",
        currency: "EUR",
        series: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = include_str!("../../../../../docs/analysis/2026-11-ronda2-retornos-eur.csv");

    #[test]
    fn portfolio_mean_matches_r016() {
        let r = trend_report(CSV).unwrap();
        let p = &r.series[0];
        assert_eq!(p.id, PORTFOLIO);
        assert_eq!(p.months.len(), 153);
        assert_eq!(p.months[0].month, "2013-02");
        // +0,080 % por mes (R016) y comprar y mantener +1,10 % (R018)
        let mean: Decimal = p.trend_mean.parse().unwrap();
        assert_eq!(mean.round_dp(5), Decimal::new(80, 5));
        let hold: Decimal = p.hold_mean.parse().unwrap();
        assert_eq!(hold.round_dp(4), Decimal::new(110, 4));
        let ids: Vec<&str> = r.series.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["cartera", "US500", "US100", "US30"]);
    }

    #[test]
    fn bad_csv_is_an_error() {
        assert!(trend_report("x").is_err());
        assert!(
            trend_report(
                "familia,instrumento,mes,retorno,retorno_costos_estresados\nA,US500,2013-02,x,1\n"
            )
            .is_err()
        );
        assert!(
            trend_report("familia,instrumento,mes,retorno,retorno_costos_estresados\n").is_err()
        );
    }
}
