//! El caso real del FVG frente al placebo para la lección 5.4 (#925): la diferencia mensual
//! real − placebo de H5.1 (programa 5), tal como la exportó la corrida (`programa_5 h51
//! --serie-mensual`) en `docs/analysis/2026-11-programa-5-h51-serie-mensual.csv`, leído al
//! compilar. Acá no se vuelve a correr nada: se arma, por timeframe, la serie combinada, su
//! promedio, una banda de ± 2 errores estándar simples (sin Newey-West: es para mirar, la prueba
//! que vota está en el informe) y el promedio de cada año.

use rust_decimal::{Decimal, MathematicalOps};
use serde::Serialize;

const HEADER_START: &str = "timeframe,mes,d";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FvgMonth {
    /// AAAA-MM.
    pub month: String,
    /// `D̄_m` combinada (real − placebo, en ATR).
    pub d: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FvgYear {
    pub year: i32,
    pub mean: String,
    pub months: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FvgSeries {
    pub timeframe: String,
    /// `true` para la prueba que vota (la primera del CSV).
    pub votes: bool,
    pub mean: String,
    pub band_low: String,
    pub band_high: String,
    pub months: Vec<FvgMonth>,
    pub years: Vec<FvgYear>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FvgReport {
    /// Las filas del registro de resultados (la que vota y la descriptiva).
    pub result_ids: [&'static str; 2],
    pub source: &'static str,
    pub series: Vec<FvgSeries>,
}

fn dec(d: Decimal) -> String {
    d.round_dp(6).normalize().to_string()
}

fn build(tf: &str, votes: bool, rows: &[(String, Decimal)]) -> Result<FvgSeries, String> {
    let n = Decimal::from(rows.len());
    if rows.len() < 2 {
        return Err(format!("{tf}: menos de dos meses"));
    }
    let mean = rows.iter().map(|r| r.1).sum::<Decimal>() / n;
    let var = rows
        .iter()
        .map(|r| (r.1 - mean) * (r.1 - mean))
        .sum::<Decimal>()
        / (n - Decimal::ONE);
    let se = (var / n)
        .sqrt()
        .ok_or_else(|| format!("{tf}: varianza negativa"))?;
    let two = Decimal::TWO;
    let mut years: Vec<FvgYear> = Vec::new();
    let mut acc: Vec<(i32, Decimal, usize)> = Vec::new();
    for (m, d) in rows {
        let y: i32 = m
            .get(..4)
            .and_then(|y| y.parse().ok())
            .ok_or_else(|| format!("mes ilegible: {m:?}"))?;
        match acc.last_mut() {
            Some(a) if a.0 == y => {
                a.1 += d;
                a.2 += 1;
            }
            _ => acc.push((y, *d, 1)),
        }
    }
    for (y, s, k) in acc {
        years.push(FvgYear {
            year: y,
            mean: dec(s / Decimal::from(k)),
            months: k,
        });
    }
    Ok(FvgSeries {
        timeframe: tf.to_owned(),
        votes,
        mean: dec(mean),
        band_low: dec(mean - two * se),
        band_high: dec(mean + two * se),
        months: rows
            .iter()
            .map(|(m, d)| FvgMonth {
                month: m.clone(),
                d: dec(*d),
            })
            .collect(),
        years,
    })
}

/// Lee el CSV (`timeframe,mes,d,d_<instrumento>…`), en el orden de sus filas. El primer timeframe
/// es el de la prueba que vota.
pub fn fvg_report(csv: &str) -> Result<FvgReport, String> {
    let mut lines = csv.lines();
    if !lines
        .next()
        .is_some_and(|h| h.trim().starts_with(HEADER_START))
    {
        return Err("la serie del programa 5 no tiene el encabezado esperado".into());
    }
    let mut groups: Vec<(String, Vec<(String, Decimal)>)> = Vec::new();
    for l in lines.filter(|l| !l.trim().is_empty()) {
        let mut c = l.trim().split(',');
        let (Some(tf), Some(m), Some(d)) = (c.next(), c.next(), c.next()) else {
            return Err(format!("fila incompleta: {l}"));
        };
        let d: Decimal = d.parse().map_err(|e| format!("número {d:?}: {e}"))?;
        match groups.iter_mut().find(|g| g.0 == tf) {
            Some(g) => g.1.push((m.to_owned(), d)),
            None => groups.push((tf.to_owned(), vec![(m.to_owned(), d)])),
        }
    }
    if groups.is_empty() {
        return Err("la serie del programa 5 está vacía".into());
    }
    let series = groups
        .iter()
        .enumerate()
        .map(|(i, (tf, rows))| build(tf, i == 0, rows))
        .collect::<Result<_, _>>()?;
    Ok(FvgReport {
        result_ids: ["R035", "R036"],
        source: "docs/analysis/2026-11-programa-5-h51-serie-mensual.csv",
        series,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "timeframe,mes,d,d_US100,d_US500\n\
        15m,2013-02,0.1,0.1,0.1\n15m,2013-03,-0.3,-0.2,-0.4\n15m,2014-01,0.2,,0.2\n\
        1h,2013-02,-0.1,-0.1,\n1h,2013-03,0.1,0.1,0.1\n";

    #[test]
    fn series_mean_band_and_years() {
        let r = fvg_report(CSV).unwrap();
        assert_eq!(r.series.len(), 2);
        let s = &r.series[0];
        assert!(s.votes && !r.series[1].votes);
        assert_eq!(s.mean, "0");
        // sd = √((0,01 + 0,09 + 0,04)/2) = √0,07; se = √(0,07/3) ≈ 0,152753
        assert_eq!(s.band_high, "0.305505");
        assert_eq!(s.band_low, "-0.305505");
        assert_eq!(s.years.len(), 2);
        assert_eq!((s.years[0].year, s.years[0].mean.as_str()), (2013, "-0.1"));
        assert_eq!(s.years[0].months, 2);
    }

    #[test]
    fn bad_csv_is_an_error() {
        assert!(fvg_report("x").is_err());
        assert!(fvg_report("timeframe,mes,d\n").is_err());
        assert!(fvg_report("timeframe,mes,d\n15m,2013-02,x\n").is_err());
        assert!(fvg_report("timeframe,mes,d\n15m,2013-02,0.1\n").is_err());
    }
}
