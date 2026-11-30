//! Herramientas de las lecciones (#925): los cálculos que piden los widgets «Interactivo» de la
//! Academia. Solo lectura, sin estado y sin base: el gateway lee la query, llama a la función
//! pura del módulo que corresponde y responde. La UI no calcula nada.
//!
//! | Ruta | Contrato | Lección |
//! |---|---|---|
//! | `GET /api/v1/academy/tools/r?size=&stop=&points=` (o `&money=`) | `academy_tool_r.v1` | 7.1 |
//! | `GET /api/v1/academy/tools/streak?equity=` | `academy_tool_streak.v1` | 7.4 |
//!
//! Los números de la query son decimales (`-?\d+(\.\d+)?`, el punto como separador); nunca se
//! parsean como `float`.

use cfds_risk::RiskConfig;
use cfds_risk::drill::{Outcome, losing_streak, r_measures};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::{Reply, param};

const PREFIX: &str = "/api/v1/academy/tools/";
/// Tope de pérdidas de la mala racha: con la configuración de hoy el kill switch llega antes.
const MAX_LOSSES: usize = 200;
/// Tope del capital, del tamaño y de los resultados (evita números absurdos en la tabla).
const MAX_INPUT: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);

/// `true` si la ruta es de este módulo (va antes que [`crate::academy::is_academy_route`]).
pub fn is_academy_tools_route(path: &str) -> bool {
    path.starts_with(PREFIX)
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json<T: Serialize>(v: &T) -> Reply {
    match serde_json::to_string(v) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: herramientas de la Academia: {e}");
            text(500, "error interno")
        }
    }
}

/// Decimal con signo opcional, sin exponente ni espacios, acotado por [`MAX_INPUT`].
fn decimal(s: &str) -> Option<Decimal> {
    let body = s.strip_prefix('-').unwrap_or(s);
    let mut parts = body.splitn(2, '.');
    let digits = |p: &str| !p.is_empty() && p.len() <= 12 && p.bytes().all(|b| b.is_ascii_digit());
    if !digits(parts.next().unwrap_or("")) || !parts.next().is_none_or(digits) {
        return None;
    }
    s.parse::<Decimal>().ok().filter(|d| d.abs() <= MAX_INPUT)
}

/// Texto del contrato: sin ceros de sobra ni exponente.
fn dec(d: Decimal, dp: u32) -> String {
    d.round_dp(dp).normalize().to_string()
}

#[derive(Serialize)]
struct RReply {
    size_per_point: String,
    stop_points: String,
    one_r: String,
    points: String,
    money: String,
    r: String,
}

#[derive(Serialize)]
struct StreakStepOut {
    n: usize,
    equity_before: String,
    drawdown_pct: String,
    factor: String,
    risk_pct: String,
    risk_money: String,
    equity_after: String,
    drawdown_after_pct: String,
    kill_switch: bool,
}

#[derive(Serialize)]
struct StreakReply {
    equity: String,
    risk_per_trade_pct: String,
    max_drawdown_pct: String,
    max_daily_loss_pct: String,
    kill_switch_equity: String,
    steps: Vec<StreakStepOut>,
}

/// Atiende `GET /api/v1/academy/tools/*`. `risk` es `config/risk.toml`, el mismo del broker.
pub fn respond_academy_tools(
    risk: &RiskConfig,
    method: &str,
    path: &str,
    query: Option<&str>,
) -> Reply {
    let rest = path.strip_prefix(PREFIX).unwrap_or_default();
    if !matches!(rest, "r" | "streak") {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET");
    }
    let num = |name: &str| param(query, name).and_then(decimal);
    if rest == "r" {
        let (Some(size), Some(stop)) = (num("size"), num("stop")) else {
            return text(400, "faltan size y stop (decimales)");
        };
        let outcome = match (num("points"), num("money")) {
            (Some(p), None) => Outcome::Points(p),
            (None, Some(m)) => Outcome::Money(m),
            _ => return text(400, "va points o money (uno solo, decimal)"),
        };
        return match r_measures(size, stop, outcome) {
            Some(m) => json(&RReply {
                size_per_point: dec(size, 4),
                stop_points: dec(stop, 4),
                one_r: dec(m.one_r, 2),
                points: dec(m.points, 4),
                money: dec(m.money, 2),
                r: dec(m.r, 4),
            }),
            None => text(400, "size y stop tienen que ser mayores que 0"),
        };
    }
    let Some(equity) = num("equity") else {
        return text(400, "falta equity (decimal)");
    };
    match losing_streak(risk, equity, MAX_LOSSES) {
        Some(s) => json(&StreakReply {
            equity: dec(equity, 2),
            risk_per_trade_pct: dec(risk.risk_per_trade_pct, 4),
            max_drawdown_pct: dec(risk.max_drawdown_pct, 4),
            max_daily_loss_pct: dec(risk.max_daily_loss_pct, 4),
            kill_switch_equity: dec(s.kill_switch_equity, 2),
            steps: s
                .steps
                .iter()
                .map(|x| StreakStepOut {
                    n: x.n,
                    equity_before: dec(x.equity_before, 2),
                    drawdown_pct: dec(x.drawdown_pct, 4),
                    factor: dec(x.factor, 4),
                    risk_pct: dec(x.risk_pct, 4),
                    risk_money: dec(x.risk_money, 2),
                    equity_after: dec(x.equity_after, 2),
                    drawdown_after_pct: dec(x.drawdown_after_pct, 4),
                    kill_switch: x.kill_switch,
                })
                .collect(),
        }),
        None => text(400, "equity tiene que ser mayor que 0"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RISK: &str = include_str!("../../../../../config/risk.toml");

    fn get(path: &str, q: &str) -> Reply {
        respond_academy_tools(&RiskConfig::from_toml(RISK).unwrap(), "GET", path, Some(q))
    }

    fn body(r: &Reply) -> serde_json::Value {
        assert_eq!(r.status, 200, "{}", r.body);
        serde_json::from_str(&r.body).unwrap()
    }

    #[test]
    fn r_converts_points_and_money() {
        let v = body(&get("/api/v1/academy/tools/r", "size=2&stop=40&points=-40"));
        assert_eq!(v["r"], "-1");
        assert_eq!(v["one_r"], "80");
        assert_eq!(v["money"], "-80");
        let v = body(&get("/api/v1/academy/tools/r", "size=2&stop=40&money=200"));
        assert_eq!(
            (v["points"].as_str(), v["r"].as_str()),
            (Some("100"), Some("2.5"))
        );
    }

    #[test]
    fn r_rejects_bad_queries() {
        for q in [
            "size=2&stop=40",
            "size=2&stop=40&points=1&money=2",
            "size=0&stop=40&points=1",
            "size=2e3&stop=40&points=1",
            "size=2&stop=-4&points=1",
            "size=2&stop=40&points=1.",
            "size=99999999999999&stop=40&points=1",
        ] {
            assert_eq!(get("/api/v1/academy/tools/r", q).status, 400, "{q}");
        }
    }

    #[test]
    fn streak_ends_at_kill_switch() {
        let v = body(&get("/api/v1/academy/tools/streak", "equity=10000"));
        assert_eq!(v["kill_switch_equity"], "8500");
        let steps = v["steps"].as_array().unwrap();
        assert_eq!(steps[0]["risk_money"], "100");
        assert_eq!(steps.last().unwrap()["kill_switch"], true);
        assert_eq!(get("/api/v1/academy/tools/streak", "equity=0").status, 400);
    }

    #[test]
    fn unknown_route_and_method() {
        let cfg = RiskConfig::from_toml(RISK).unwrap();
        assert_eq!(
            respond_academy_tools(&cfg, "GET", "/api/v1/academy/tools/x", None).status,
            404
        );
        assert_eq!(
            respond_academy_tools(&cfg, "POST", "/api/v1/academy/tools/r", None).status,
            405
        );
    }
}
