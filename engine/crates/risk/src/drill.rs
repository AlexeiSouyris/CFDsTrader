//! Ejercicios de la Academia sobre el riesgo (#925, lecciones 7.1 y 7.4): las mismas reglas del
//! módulo, aplicadas a números que elige quien estudia. Funciones puras; la UI solo las muestra.
//!
//! - [`r_measures`]: puntos ↔ € ↔ R con un tamaño y una distancia al stop (lección 7.1). Sin el
//!   colchón por gaps: es la medida del examen de replay (1 R = tamaño × distancia al stop).
//! - [`losing_streak`]: una mala racha (lección 7.4). En cada paso se pierde 1 R entero; el riesgo
//!   del paso es el de [`crate::check`] con la cuenta en ese punto (riesgo por operación × factor de
//!   la reducción gradual por caída × capital actual), hasta que la caída llega al kill switch.

use rust_decimal::Decimal;

use crate::RiskConfig;

/// El resultado de una operación, como lo da quien estudia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// En puntos (positivo: a favor).
    Points(Decimal),
    /// En la moneda de la cuenta.
    Money(Decimal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RMeasures {
    /// 1 R = tamaño × distancia al stop.
    pub one_r: Decimal,
    pub points: Decimal,
    pub money: Decimal,
    pub r: Decimal,
}

/// Puntos, dinero y R de un resultado. `None` si el tamaño o la distancia al stop no son > 0.
pub fn r_measures(
    size_per_point: Decimal,
    stop_points: Decimal,
    outcome: Outcome,
) -> Option<RMeasures> {
    if size_per_point <= Decimal::ZERO || stop_points <= Decimal::ZERO {
        return None;
    }
    let one_r = size_per_point * stop_points;
    let (points, money) = match outcome {
        Outcome::Points(p) => (p, p * size_per_point),
        Outcome::Money(m) => (m / size_per_point, m),
    };
    Some(RMeasures {
        one_r,
        points,
        money,
        r: money / one_r,
    })
}

/// Un paso de la mala racha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreakStep {
    /// Número de la pérdida (1, 2, …).
    pub n: usize,
    /// Capital antes de la operación.
    pub equity_before: Decimal,
    /// Caída desde el máximo antes de la operación, en %.
    pub drawdown_pct: Decimal,
    /// Factor de la reducción gradual con esa caída.
    pub factor: Decimal,
    /// Riesgo por operación en % (el de la configuración × factor).
    pub risk_pct: Decimal,
    /// 1 R en dinero, redondeado al centavo: lo que se pierde en este paso.
    pub risk_money: Decimal,
    pub equity_after: Decimal,
    /// Caída desde el máximo después de la pérdida, en %.
    pub drawdown_after_pct: Decimal,
    /// La pérdida llevó la caída al kill switch: no hay más operaciones.
    pub kill_switch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Streak {
    /// Capital con el que salta el kill switch (máximo × (1 − tope)).
    pub kill_switch_equity: Decimal,
    pub steps: Vec<StreakStep>,
}

/// Caída en % desde `peak` (≥ 0).
fn drawdown_pct(peak: Decimal, equity: Decimal) -> Decimal {
    ((Decimal::ONE - equity / peak) * Decimal::ONE_HUNDRED).max(Decimal::ZERO)
}

/// Hasta `max_losses` pérdidas de 1 R seguidas desde `equity` (que es también el máximo). Corta en
/// la que lleva la caída al kill switch. `None` si `equity` no es > 0.
pub fn losing_streak(cfg: &RiskConfig, equity: Decimal, max_losses: usize) -> Option<Streak> {
    if equity <= Decimal::ZERO {
        return None;
    }
    let peak = equity;
    let mut eq = equity;
    let mut steps = Vec::new();
    for n in 1..=max_losses {
        let dd = drawdown_pct(peak, eq);
        let factor = cfg.drawdown_scaling.scale(dd);
        let risk_pct = cfg.risk_per_trade_pct * factor;
        let risk_money = (eq * risk_pct / Decimal::ONE_HUNDRED).round_dp(2);
        let after = eq - risk_money;
        let dd_after = drawdown_pct(peak, after);
        let kill = dd_after >= cfg.max_drawdown_pct;
        steps.push(StreakStep {
            n,
            equity_before: eq,
            drawdown_pct: dd,
            factor,
            risk_pct,
            risk_money,
            equity_after: after,
            drawdown_after_pct: dd_after,
            kill_switch: kill,
        });
        eq = after;
        if kill {
            break;
        }
    }
    Some(Streak {
        kill_switch_equity: peak * (Decimal::ONE - cfg.max_drawdown_pct / Decimal::ONE_HUNDRED),
        steps,
    })
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    const RISK: &str = include_str!("../../../../config/risk.toml");

    fn cfg() -> RiskConfig {
        RiskConfig::from_toml(RISK).unwrap()
    }

    #[test]
    fn r_from_points_and_money_match_lesson_7_1() {
        // 3 €/punto, stop a 20, +50 puntos → +2,5 R (ejercicio de la lección)
        let m = r_measures(dec!(3), dec!(20), Outcome::Points(dec!(50))).unwrap();
        assert_eq!((m.one_r, m.money, m.r), (dec!(60), dec!(150), dec!(2.5)));
        // 2 €/punto, stop a 40, +200 € → +2,5 R y 100 puntos
        let m = r_measures(dec!(2), dec!(40), Outcome::Money(dec!(200))).unwrap();
        assert_eq!((m.points, m.r), (dec!(100), dec!(2.5)));
        // −40 puntos → −1 R
        let m = r_measures(dec!(2), dec!(40), Outcome::Points(dec!(-40))).unwrap();
        assert_eq!(m.r, dec!(-1));
    }

    #[test]
    fn r_rejects_non_positive_size_or_stop() {
        assert!(r_measures(dec!(0), dec!(20), Outcome::Points(dec!(1))).is_none());
        assert!(r_measures(dec!(1), dec!(-5), Outcome::Points(dec!(1))).is_none());
    }

    #[test]
    fn streak_shrinks_risk_and_stops_at_kill_switch() {
        let s = losing_streak(&cfg(), dec!(10000), 200).unwrap();
        assert_eq!(s.kill_switch_equity, dec!(8500));
        let first = s.steps[0];
        assert_eq!((first.factor, first.risk_money), (dec!(1), dec!(100)));
        // el factor nunca sube y el riesgo en dinero nunca crece
        for w in s.steps.windows(2) {
            assert!(w[1].factor <= w[0].factor);
            assert!(w[1].risk_money <= w[0].risk_money);
            assert_eq!(w[1].equity_before, w[0].equity_after);
        }
        let last = s.steps.last().unwrap();
        assert!(last.kill_switch);
        assert!(last.equity_after <= dec!(8500));
        assert!(s.steps[..s.steps.len() - 1].iter().all(|x| !x.kill_switch));
        // al final del tramo, 0,25 % del capital
        assert_eq!(last.factor, dec!(0.25));
    }

    #[test]
    fn streak_factor_matches_lesson_example() {
        // 7,5 % de caída → factor 0,75 (lección 7.4): el paso con 9.250 € de capital
        let c = cfg();
        assert_eq!(c.drawdown_scaling.scale(dec!(7.5)), dec!(0.75));
        let s = losing_streak(&c, dec!(10000), 3).unwrap();
        assert_eq!(s.steps.len(), 3);
        assert!(losing_streak(&c, dec!(0), 3).is_none());
    }
}
