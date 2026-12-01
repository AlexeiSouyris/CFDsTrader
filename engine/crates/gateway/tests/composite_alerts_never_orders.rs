//! Alertas compuestas (#1121): solo avisan. Ni el módulo del gateway ni el cálculo usan el broker,
//! el runner, el riesgo ni las órdenes, y nada de eso lee sus avisos.

use std::path::PathBuf;

#[test]
fn composite_alerts_never_reach_orders() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    for file in [
        root.join("gateway/src/composite_alerts.rs"),
        root.join("analytics/src/composite_alerts.rs"),
    ] {
        let src = std::fs::read_to_string(&file).unwrap();
        for banned in [
            "cfds_broker",
            "cfds_runner",
            "cfds_risk",
            "cfds_strategy",
            "crate::paper",
            "paper_runner",
            "submit",
            "kill_switch",
        ] {
            assert!(
                !src.contains(banned),
                "{} no debe usar {banned}",
                file.display()
            );
        }
    }
    // El crate del cálculo no depende de nada que opere.
    let manifest = std::fs::read_to_string(root.join("analytics/Cargo.toml")).unwrap();
    for banned in ["cfds-broker", "cfds-runner", "cfds-risk", "cfds-strategy"] {
        assert!(
            !manifest.contains(banned),
            "cfds-analytics depende de {banned}"
        );
    }
    // Y nada que opera lee los avisos.
    for krate in ["runner", "broker", "risk", "strategy"] {
        let dir = root.join(krate).join("src");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !text.contains("composite_alert"),
                    "{} lee alertas compuestas",
                    path.display()
                );
            }
        }
    }
}
