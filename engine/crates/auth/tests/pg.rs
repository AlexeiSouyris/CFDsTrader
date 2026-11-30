//! El ingreso contra PostgreSQL **real** (#960, migración 0060): alta, ingreso, reuso del código,
//! bloqueo, sesiones y reseteo, desde una sesión de solo lectura (como el gateway), y el registro
//! de auditoría de solo agregar. Necesita `DATABASE_URL` de una base de pruebas (`cfds_test…`);
//! marcado `#[ignore]` (el CI lo corre con `-- --ignored`).
//!
//! La tabla `members` admite una sola cuenta: este test la deja como la encuentra solo en una base
//! de pruebas, y es el único que la usa.

use cfds_auth::pg::PgAuthStore;
use cfds_auth::totp::Totp;
use cfds_auth::{Auth, AuthConfig, AuthError, EnrollFinish, Gate, LoginRequest, REPO_CONFIG};
use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};

const KEY: &str = "8f1e2d3c4b5a69788796a5b4c3d2e1f00112233445566778899aabbccddeeff0";

fn read_only(url: &str) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}options=-c%20default_transaction_read_only%3Don")
}

const T: Totp = Totp {
    digits: 6,
    step_secs: 30,
    skew_steps: 1,
};

#[tokio::test]
#[ignore = "necesita PostgreSQL: DATABASE_URL"]
async fn the_whole_flow_against_postgres() {
    let url = cfds_storage::test_db::test_database_url();
    PgStore::connect(&url)
        .await
        .unwrap()
        .migrate()
        .await
        .unwrap();
    let rw = PgAuthStore::connect(&url).await.unwrap();
    // Una hora propia de esta corrida, lejos en el futuro (las filas de corridas anteriores no
    // molestan: el reseteo de abajo deja la cuenta como "reseteada").
    let now: DateTime<Utc> =
        DateTime::from_timestamp(Utc::now().timestamp() + 86_400 * 3650, 0).unwrap();
    let cfg = AuthConfig::from_toml(REPO_CONFIG).unwrap();

    // Como auth_enroll: con la conexión de escritura, sin clave. Si quedó una cuenta activa de
    // otra corrida, primero se resetea.
    let cli = Auth::new(rw.clone(), cfg.clone(), None);
    let code = match cli.issue_enroll_code(now).await {
        Ok((c, _)) => c,
        Err(AuthError::AlreadyEnrolled) => cli.reset(now).await.unwrap().0,
        Err(e) => panic!("{e:?}"),
    };

    // El gateway: sesión de solo lectura.
    let ro = PgAuthStore::connect(&read_only(&url)).await.unwrap();
    let a = Auth::new(ro, cfg, Some(KEY));
    let start = a.enroll_start(&code, now).await.unwrap();
    let secret = data_encoding::BASE32_NOPAD
        .decode(start.secret.as_bytes())
        .unwrap();
    let done = a
        .enroll_finish(
            &EnrollFinish {
                code: &code,
                email: "dueno@ejemplo.com",
                password: "una contraseña bien larga",
                totp: &T.code_at(&secret, T.step(now)),
            },
            now,
        )
        .await
        .unwrap();
    assert_eq!(done.recovery_codes.len(), 10);
    assert!(matches!(
        a.gate(Some(&done.session.token), now).await.unwrap(),
        Gate::Session(_)
    ));
    assert_eq!(a.gate(None, now).await.unwrap(), Gate::NoSession);
    // El código de alta no se reusa.
    assert_eq!(
        a.enroll_start(&code, now).await.unwrap_err(),
        AuthError::AlreadyEnrolled
    );

    let later = now + TimeDelta::seconds(60);
    let c = T.code_at(&secret, T.step(later));
    let ok = LoginRequest {
        email: "dueno@ejemplo.com",
        password: "una contraseña bien larga",
        code: Some(&c),
        recovery_code: None,
    };
    let s = a.login(&ok, later).await.unwrap();
    // Reuso del mismo código: no.
    assert_eq!(a.login(&ok, later).await.unwrap_err(), AuthError::Invalid);
    // Código de recuperación: una vez.
    let rec = LoginRequest {
        code: None,
        recovery_code: Some(&done.recovery_codes[3]),
        ..ok.clone()
    };
    a.login(&rec, later).await.unwrap();
    assert_eq!(a.login(&rec, later).await.unwrap_err(), AuthError::Invalid);
    // Bloqueo: ya hay 1 fallo seguido (el reuso del código de recuperación); 3 más y el 5.º bloquea.
    let bad = LoginRequest {
        password: "equivocada pero larga",
        ..ok.clone()
    };
    for _ in 0..3 {
        assert_eq!(a.login(&bad, later).await.unwrap_err(), AuthError::Invalid);
    }
    assert!(matches!(
        a.login(&bad, later).await.unwrap_err(),
        AuthError::Locked { .. }
    ));
    // Cerrar todas.
    assert!(a.logout_all(later, "test").await.unwrap() >= 2);
    assert_eq!(
        a.gate(Some(&s.token), later).await.unwrap(),
        Gate::NoSession
    );

    // Registro: solo agregar.
    let events = rw.latest_events(50).await.unwrap();
    assert!(events.iter().any(|e| e.2 == "lockout"));
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let upd = sqlx::query("UPDATE member_auth_events SET detail = 'x'")
        .execute(&pool)
        .await;
    assert!(upd.is_err(), "member_auth_events es de solo agregar");
    let del = sqlx::query("DELETE FROM member_auth_events")
        .execute(&pool)
        .await;
    assert!(del.is_err());

    // Se deja la cuenta reseteada (como auth_reset).
    cli.reset(later).await.unwrap();
    assert_eq!(
        a.gate(Some(&done.session.token), later).await.unwrap(),
        Gate::NoSession
    );
}
