//! El ingreso de punta a punta con una tienda en memoria (#960): alta, ingreso, bloqueo,
//! códigos de recuperación, sesiones y reseteo, con sus casos borde.

use cfds_auth::secret::Key;
use cfds_auth::store::EventKind;
use cfds_auth::totp::Totp;
use cfds_auth::{
    Auth, AuthConfig, AuthError, BeforeEnrollment, EnrollFinish, Gate, LoginRequest, MemStore,
    REPO_CONFIG,
};
use chrono::{DateTime, TimeDelta, Utc};

const KEY: &str = "8f1e2d3c4b5a69788796a5b4c3d2e1f00112233445566778899aabbccddeeff0";
const EMAIL: &str = "dueno@ejemplo.com";
const PASSWORD: &str = "una contraseña bien larga";

fn t0() -> DateTime<Utc> {
    "2026-11-30T12:00:00Z".parse().unwrap()
}

fn auth() -> Auth<MemStore> {
    Auth::new(
        MemStore::default(),
        AuthConfig::from_toml(REPO_CONFIG).unwrap(),
        Some(KEY),
    )
}

const T: Totp = Totp {
    digits: 6,
    step_secs: 30,
    skew_steps: 1,
};

/// El secreto en claro que guardó el alta (para calcular códigos como la app).
fn secret_of(a: &Auth<MemStore>) -> Vec<u8> {
    let sealed = a.store.stored_account().unwrap().totp_secret.unwrap();
    Key::from_hex(KEY)
        .unwrap()
        .open(&sealed, b"cfds-auth/totp/v1/owner")
        .unwrap()
        .to_vec()
}

fn code_at(secret: &[u8], now: DateTime<Utc>) -> String {
    T.code_at(secret, T.step(now))
}

fn base32_decode(s: &str) -> Vec<u8> {
    data_encoding::BASE32_NOPAD.decode(s.as_bytes()).unwrap()
}

/// Alta completa: devuelve el secreto, los códigos de recuperación y el token de la sesión.
async fn enrolled(a: &Auth<MemStore>) -> (Vec<u8>, Vec<String>, String) {
    let (code, _) = a.issue_enroll_code(t0()).await.unwrap();
    let start = a.enroll_start(&code, t0()).await.unwrap();
    let secret = base32_decode(&start.secret);
    let done = a
        .enroll_finish(
            &EnrollFinish {
                code: &code,
                email: EMAIL,
                password: PASSWORD,
                totp: &code_at(&secret, t0()),
            },
            t0(),
        )
        .await
        .unwrap();
    (secret, done.recovery_codes, done.session.token)
}

fn login<'a>(code: &'a str) -> LoginRequest<'a> {
    LoginRequest {
        email: EMAIL,
        password: PASSWORD,
        code: Some(code),
        recovery_code: None,
    }
}

fn with(recovery: &str) -> LoginRequest<'_> {
    LoginRequest {
        email: EMAIL,
        password: PASSWORD,
        code: None,
        recovery_code: Some(recovery),
    }
}

fn kinds(a: &Auth<MemStore>) -> Vec<EventKind> {
    a.store.events().iter().map(|e| e.kind).collect()
}

#[tokio::test]
async fn enrollment_creates_the_account_recovery_codes_and_a_session() {
    let a = auth();
    // Antes del alta, con before_enrollment = "open": la API pasa como hasta hoy.
    assert_eq!(a.gate(None, t0()).await.unwrap(), Gate::Open);
    let st = a.status(None, t0()).await.unwrap();
    assert!(!st.enrolled && !st.required);

    let (code, expires) = a.issue_enroll_code(t0()).await.unwrap();
    assert_eq!(expires, t0() + TimeDelta::minutes(30));
    assert_eq!(code.len(), 24, "5 grupos de 4 con guiones: {code}");
    let start = a.enroll_start(&code, t0()).await.unwrap();
    assert!(start.otpauth_uri.starts_with("otpauth://totp/CFDsTrader:"));
    assert!(
        start
            .otpauth_uri
            .contains(&format!("secret={}", start.secret))
    );
    let secret = base32_decode(&start.secret);
    assert_eq!(secret.len(), 20);

    // El código se acepta con guiones o sin ellos, en minúsculas.
    let done = a
        .enroll_finish(
            &EnrollFinish {
                code: &code.to_lowercase().replace('-', ""),
                email: "Dueno@Ejemplo.com",
                password: PASSWORD,
                totp: &code_at(&secret, t0()),
            },
            t0(),
        )
        .await
        .unwrap();
    assert_eq!(done.recovery_codes.len(), 10);
    let mut uniq = done.recovery_codes.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), 10);
    assert_eq!(done.session.expires_at, t0() + TimeDelta::days(7));

    let acc = a.store.stored_account().unwrap();
    assert_eq!(acc.email, EMAIL);
    assert!(
        acc.password_hash
            .as_deref()
            .unwrap()
            .starts_with("$argon2id$")
    );
    // El secreto no se guarda en claro.
    assert!(
        !acc.totp_secret
            .as_ref()
            .unwrap()
            .windows(20)
            .any(|w| w == secret.as_slice())
    );
    // El token no se guarda en claro: solo su SHA-256.
    assert!(!a.store.session_hashes().contains(&done.session.token));
    assert_eq!(secret_of(&a), secret);

    // Desde el alta, la API pide sesión: con la cookie, pasa; sin ella, no.
    assert_eq!(
        a.gate(Some(&done.session.token), t0()).await.unwrap(),
        Gate::Session(t0() + TimeDelta::days(7))
    );
    assert_eq!(a.gate(None, t0()).await.unwrap(), Gate::NoSession);
    assert_eq!(a.gate(Some("basura"), t0()).await.unwrap(), Gate::NoSession);
    let st = a.status(Some(&done.session.token), t0()).await.unwrap();
    assert!(st.enrolled && st.required && st.session_expires_at.is_some());
    assert_eq!(
        kinds(&a),
        [
            EventKind::EnrollCodeIssued,
            EventKind::EnrollStarted,
            EventKind::EnrollCompleted
        ]
    );
}

#[tokio::test]
async fn the_enroll_code_is_single_use_and_expires() {
    let a = auth();
    let (code, _) = a.issue_enroll_code(t0()).await.unwrap();
    // Vencido.
    let late = t0() + TimeDelta::minutes(31);
    assert_eq!(
        a.enroll_start(&code, late).await.unwrap_err(),
        AuthError::InvalidEnrollCode
    );
    // Inexistente o con otro formato.
    assert_eq!(
        a.enroll_start("AAAA-BBBB-CCCC-DDDD-EEEE", t0())
            .await
            .unwrap_err(),
        AuthError::InvalidEnrollCode
    );
    assert_eq!(
        a.enroll_start("<script>", t0()).await.unwrap_err(),
        AuthError::InvalidEnrollCode
    );
    // Un código nuevo anula el anterior.
    let (second, _) = a.issue_enroll_code(t0()).await.unwrap();
    assert_eq!(
        a.enroll_start(&code, t0()).await.unwrap_err(),
        AuthError::InvalidEnrollCode
    );
    let start = a.enroll_start(&second, t0()).await.unwrap();
    let secret = base32_decode(&start.secret);
    let finish = EnrollFinish {
        code: &second,
        email: EMAIL,
        password: PASSWORD,
        totp: &code_at(&secret, t0()),
    };
    a.enroll_finish(&finish, t0()).await.unwrap();
    // Ya usado: ni para empezar ni para terminar otra vez; y no se emiten códigos con cuenta.
    assert_eq!(
        a.enroll_start(&second, t0()).await.unwrap_err(),
        AuthError::AlreadyEnrolled
    );
    assert_eq!(
        a.enroll_finish(&finish, t0()).await.unwrap_err(),
        AuthError::AlreadyEnrolled
    );
    assert_eq!(
        a.issue_enroll_code(t0()).await.unwrap_err(),
        AuthError::AlreadyEnrolled
    );
    assert!(kinds(&a).contains(&EventKind::EnrollFailed));
}

#[tokio::test]
async fn enrollment_rejects_a_wrong_totp_weak_password_or_bad_email() {
    let a = auth();
    let (code, _) = a.issue_enroll_code(t0()).await.unwrap();
    // Sin el QR primero.
    let early = a
        .enroll_finish(
            &EnrollFinish {
                code: &code,
                email: EMAIL,
                password: PASSWORD,
                totp: "123456",
            },
            t0(),
        )
        .await
        .unwrap_err();
    assert!(matches!(early, AuthError::BadInput(_)), "{early:?}");
    let start = a.enroll_start(&code, t0()).await.unwrap();
    let secret = base32_decode(&start.secret);
    let good = code_at(&secret, t0());
    let wrong = if good == "000000" { "111111" } else { "000000" };
    for (email, password, totp, want) in [
        (EMAIL, PASSWORD, wrong, "Invalid"),
        (EMAIL, "corta", good.as_str(), "BadInput"),
        ("no-es-email", PASSWORD, good.as_str(), "BadInput"),
    ] {
        let e = a
            .enroll_finish(
                &EnrollFinish {
                    code: &code,
                    email,
                    password,
                    totp,
                },
                t0(),
            )
            .await
            .unwrap_err();
        assert!(format!("{e:?}").starts_with(want), "{e:?}");
    }
    // Nada se guardó y el código sigue sirviendo.
    assert!(a.store.stored_account().is_none());
    a.enroll_finish(
        &EnrollFinish {
            code: &code,
            email: EMAIL,
            password: PASSWORD,
            totp: &good,
        },
        t0(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn login_needs_password_and_a_fresh_totp() {
    let a = auth();
    let (secret, _, _) = enrolled(&a).await;
    // El código del alta (mismo paso) ya no vale.
    assert_eq!(
        a.login(&login(&code_at(&secret, t0())), t0())
            .await
            .unwrap_err(),
        AuthError::Invalid
    );
    let now = t0() + TimeDelta::seconds(60);
    let code = code_at(&secret, now);
    // Contraseña o email equivocados: error genérico.
    for req in [
        LoginRequest {
            password: "otra contraseña larga",
            ..login(&code)
        },
        LoginRequest {
            email: "otro@ejemplo.com",
            ..login(&code)
        },
    ] {
        assert_eq!(a.login(&req, now).await.unwrap_err(), AuthError::Invalid);
    }
    // Sin segundo factor, o con los dos.
    let e = a
        .login(
            &LoginRequest {
                code: None,
                ..login(&code)
            },
            now,
        )
        .await
        .unwrap_err();
    assert!(matches!(e, AuthError::BadInput(_)));
    let e = a
        .login(
            &LoginRequest {
                recovery_code: Some("AAAA-BBBB-CCCC-DDDD"),
                ..login(&code)
            },
            now,
        )
        .await
        .unwrap_err();
    assert!(matches!(e, AuthError::BadInput(_)));
    // Bueno: sesión de 7 días; los fallos vuelven a cero.
    let s = a.login(&login(&code), now).await.unwrap();
    assert_eq!(s.expires_at, now + TimeDelta::days(7));
    assert_eq!(a.store.stored_account().unwrap().failed_attempts, 0);
    // El mismo código otra vez (reuso): no.
    assert_eq!(
        a.login(&login(&code), now + TimeDelta::seconds(5))
            .await
            .unwrap_err(),
        AuthError::Invalid
    );
    // Un código de hace 2 pasos (vencido): no. El del paso siguiente: sí.
    let later = now + TimeDelta::seconds(90);
    assert_eq!(
        a.login(&login(&code_at(&secret, now)), later)
            .await
            .unwrap_err(),
        AuthError::Invalid
    );
    a.login(&login(&code_at(&secret, later)), later)
        .await
        .unwrap();
    assert!(kinds(&a).contains(&EventKind::LoginOk));
}

#[tokio::test]
async fn five_failures_lock_the_account_until_the_unlock_time() {
    let a = auth();
    let (secret, _, _) = enrolled(&a).await;
    let now = t0() + TimeDelta::minutes(1);
    let bad = LoginRequest {
        password: "contraseña equivocada",
        ..login("123456")
    };
    for i in 1..=4 {
        assert_eq!(
            a.login(&bad, now).await.unwrap_err(),
            AuthError::Invalid,
            "{i}"
        );
    }
    let until = now + TimeDelta::minutes(15);
    assert_eq!(
        a.login(&bad, now).await.unwrap_err(),
        AuthError::Locked { until }
    );
    // Bloqueada: ni con todo bien entra, y no se gasta el código.
    let during = now + TimeDelta::minutes(14);
    let good = code_at(&secret, during);
    assert_eq!(
        a.login(&login(&good), during).await.unwrap_err(),
        AuthError::Locked { until }
    );
    assert!(a.store.stored_account().unwrap().last_totp_step < T.step(during));
    // Al vencer el bloqueo, entra; un fallo después empieza la cuenta de cero.
    let after = until + TimeDelta::seconds(1);
    assert_eq!(a.login(&bad, after).await.unwrap_err(), AuthError::Invalid);
    assert_eq!(a.store.stored_account().unwrap().failed_attempts, 1);
    a.login(&login(&code_at(&secret, after)), after)
        .await
        .unwrap();
    assert_eq!(a.store.stored_account().unwrap().failed_attempts, 0);
    let k = kinds(&a);
    assert!(k.contains(&EventKind::Lockout));
    assert!(k.contains(&EventKind::LoginWhileLocked));
    // Un TOTP equivocado también cuenta.
    let later = after + TimeDelta::minutes(1);
    for _ in 0..5 {
        let _ = a.login(&login("000000"), later).await;
    }
    assert!(a.store.stored_account().unwrap().locked_until.is_some());
}

#[tokio::test]
async fn a_recovery_code_works_once() {
    let a = auth();
    let (_, codes, _) = enrolled(&a).await;
    let now = t0() + TimeDelta::minutes(1);
    let first = codes[0].to_lowercase();
    let first = first.as_str();
    a.login(&with(first), now).await.unwrap();
    assert_eq!(
        a.login(&with(first), now).await.unwrap_err(),
        AuthError::Invalid
    );
    assert_eq!(
        a.login(&with("AAAA-BBBB-CCCC-DDDD"), now)
            .await
            .unwrap_err(),
        AuthError::Invalid
    );
    let ev = a.store.events();
    let used = ev
        .iter()
        .find(|e| e.kind == EventKind::RecoveryCodeUsed)
        .unwrap();
    assert_eq!(used.detail, "quedan 9 códigos de recuperación");
    // Con la contraseña equivocada no se gasta un código.
    let second = codes[1].as_str();
    let bad = LoginRequest {
        password: "contraseña equivocada",
        ..with(second)
    };
    assert_eq!(a.login(&bad, now).await.unwrap_err(), AuthError::Invalid);
    a.login(&with(second), now).await.unwrap();
}

#[tokio::test]
async fn sessions_expire_and_can_be_closed_one_or_all() {
    let a = auth();
    let (secret, _, s1) = enrolled(&a).await;
    let now = t0() + TimeDelta::minutes(1);
    let s2 = a
        .login(&login(&code_at(&secret, now)), now)
        .await
        .unwrap()
        .token;
    // Vence a los 7 días justos.
    let end = t0() + TimeDelta::days(7);
    assert!(
        a.session(Some(&s1), end - TimeDelta::seconds(1))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(a.session(Some(&s1), end).await.unwrap(), None);
    assert_eq!(a.gate(Some(&s1), end).await.unwrap(), Gate::NoSession);
    // Cerrar una: la otra sigue.
    a.logout(Some(&s1), now).await.unwrap();
    assert_eq!(a.session(Some(&s1), now).await.unwrap(), None);
    assert!(a.session(Some(&s2), now).await.unwrap().is_some());
    // Cerrar todas.
    let s3 = a
        .login(
            &login(&code_at(&secret, now + TimeDelta::seconds(30))),
            now + TimeDelta::seconds(30),
        )
        .await
        .unwrap()
        .token;
    assert_eq!(a.logout_all(now, "Ajustes").await.unwrap(), 2);
    assert_eq!(a.session(Some(&s2), now).await.unwrap(), None);
    assert_eq!(a.session(Some(&s3), now).await.unwrap(), None);
    // Cerrar sin sesión no falla.
    a.logout(None, now).await.unwrap();
    assert!(kinds(&a).contains(&EventKind::LogoutAll));
}

#[tokio::test]
async fn reset_revokes_everything_and_keeps_the_api_closed() {
    let a = auth();
    let (secret, codes, token) = enrolled(&a).await;
    let now = t0() + TimeDelta::minutes(1);
    let (code, _) = a.reset(now).await.unwrap();
    // Nadie entra: ni la sesión vieja, ni la contraseña, ni un código de recuperación.
    assert_eq!(a.gate(Some(&token), now).await.unwrap(), Gate::NoSession);
    assert_eq!(a.gate(None, now).await.unwrap(), Gate::NoSession);
    assert_eq!(
        a.login(&login(&code_at(&secret, now)), now)
            .await
            .unwrap_err(),
        AuthError::NotEnrolled
    );
    let st = a.status(None, now).await.unwrap();
    assert!(!st.enrolled && st.required, "el reseteo no abre la API");
    // Con un Auth nuevo (el gateway reiniciado) tampoco se abre.
    let fresh = Auth::new(
        a.store,
        AuthConfig::from_toml(REPO_CONFIG).unwrap(),
        Some(KEY),
    );
    assert_eq!(fresh.gate(None, now).await.unwrap(), Gate::NoSession);
    // El alta nueva funciona con el código que imprimió el reseteo.
    let start = fresh.enroll_start(&code, now).await.unwrap();
    let secret2 = base32_decode(&start.secret);
    assert_ne!(secret2, secret);
    let done = fresh
        .enroll_finish(
            &EnrollFinish {
                code: &code,
                email: EMAIL,
                password: "otra contraseña nueva",
                totp: &code_at(&secret2, now),
            },
            now,
        )
        .await
        .unwrap();
    assert!(done.recovery_codes.iter().all(|c| !codes.contains(c)));
    let ev = fresh.store.events();
    assert!(ev.iter().any(|e| e.kind == EventKind::Reset));
    // Sin secretos en el registro.
    for e in &ev {
        assert!(!e.detail.contains(PASSWORD) && !e.detail.contains(&code));
    }
}

#[tokio::test]
async fn closed_before_enrollment_and_no_key() {
    let mut cfg = AuthConfig::from_toml(REPO_CONFIG).unwrap();
    cfg.before_enrollment = BeforeEnrollment::Closed;
    let a = Auth::new(MemStore::default(), cfg, Some(KEY));
    assert_eq!(a.gate(None, t0()).await.unwrap(), Gate::NoSession);
    // Sin clave (o inválida): el alta y el ingreso quedan apagados.
    let a = Auth::new(
        MemStore::default(),
        AuthConfig::from_toml(REPO_CONFIG).unwrap(),
        None,
    );
    assert!(a.key_problem().is_some());
    let (code, _) = a.issue_enroll_code(t0()).await.unwrap();
    assert!(matches!(
        a.enroll_start(&code, t0()).await.unwrap_err(),
        AuthError::Unavailable(_)
    ));
    let a = Auth::new(
        MemStore::default(),
        AuthConfig::from_toml(REPO_CONFIG).unwrap(),
        Some("corta"),
    );
    assert!(a.key_problem().is_some());
    // Sin cuenta no hay ingreso.
    let a = auth();
    assert_eq!(
        a.login(&login("123456"), t0()).await.unwrap_err(),
        AuthError::NotEnrolled
    );
}
