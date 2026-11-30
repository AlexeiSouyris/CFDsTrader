//! Notas del Diario (#923): `GET` y `POST /api/v1/journal/notes`. Notas de ejemplo con la forma de
//! `journal_note.v1`, sin base real: el almacén es falso y recuerda qué le llegó.

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_gateway::journal::{
    DEFAULT_LIMIT, MAX_NOTE_BODY, NoteStore, NoteWrite, is_journal_route, is_notes_route,
    respond_notes,
};
use cfds_gateway::paper::HttpIn;
use cfds_journal::notes::{JournalNote, NoteDraft};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

const TOKEN: &str = "token-de-prueba";
const PATH: &str = "/api/v1/journal/notes";
const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

/// Resuelve los `$ref` entre contratos con los archivos del repo, sin red.
struct Local;

impl jsonschema::Retrieve for Local {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let name = uri.as_str().rsplit('/').next().ok_or("uri sin archivo")?;
        Ok(serde_json::from_str(&std::fs::read_to_string(
            contracts().join(name),
        )?)?)
    }
}

fn validator(file: &str, pointer: Option<&str>) -> jsonschema::Validator {
    let mut schema: Value =
        serde_json::from_str(&std::fs::read_to_string(contracts().join(file)).unwrap()).unwrap();
    if let Some(p) = pointer {
        // el borrador es un $defs del mismo archivo: se valida con una referencia a él
        let id = schema["$id"].as_str().unwrap().to_owned();
        schema = json!({ "$ref": format!("{id}#{p}") });
    }
    jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap()
}

fn assert_valid(v: &jsonschema::Validator, doc: &Value) {
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}\n{doc}");
}

fn now() -> DateTime<Utc> {
    "2026-11-30T18:04:05.123456789Z".parse().unwrap()
}

fn draft() -> Value {
    json!({
        "id": ID, "followed_plan": "partly",
        "what_happened": "Entré antes del cierre de la vela.\nEl stop estaba bien puesto.",
        "what_to_change": "Esperar el cierre."
    })
}

/// Almacén de prueba en memoria, con la misma regla de idempotencia que PostgreSQL.
#[derive(Default)]
struct Fake {
    notes: Mutex<Vec<JournalNote>>,
    asked: Mutex<Vec<u32>>,
    writes: Mutex<u32>,
    fail: bool,
}

impl NoteStore for Fake {
    async fn notes(&self, limit: u32) -> Result<Vec<JournalNote>, String> {
        if self.fail {
            return Err("PostgreSQL: password authentication failed".into());
        }
        self.asked.lock().unwrap().push(limit);
        let mut all = self.notes.lock().unwrap().clone();
        all.reverse();
        all.truncate(limit as usize);
        Ok(all)
    }

    async fn record_note(&self, draft: NoteDraft, now: DateTime<Utc>) -> Result<NoteWrite, String> {
        if self.fail {
            return Err("PostgreSQL: password authentication failed".into());
        }
        *self.writes.lock().unwrap() += 1;
        let mut notes = self.notes.lock().unwrap();
        if let Some(n) = notes.iter().find(|n| n.id == draft.id) {
            return Ok(if n.same_content(&draft) {
                NoteWrite::Unchanged(n.clone())
            } else {
                NoteWrite::Conflict
            });
        }
        let note = draft.at(now);
        notes.push(note.clone());
        Ok(NoteWrite::Inserted(note))
    }
}

async fn post(store: &Fake, token: Option<&str>, ct: Option<&str>, body: &[u8]) -> (u16, String) {
    let r = respond_notes(
        store,
        Some(TOKEN),
        None,
        HttpIn {
            method: "POST",
            path: PATH,
            token,
            content_type: ct,
            body,
        },
        now(),
    )
    .await;
    (r.status, r.body)
}

async fn post_json(store: &Fake, body: &Value) -> (u16, String) {
    post(
        store,
        Some(TOKEN),
        Some("application/json"),
        body.to_string().as_bytes(),
    )
    .await
}

async fn get(store: &Fake, method: &str, query: Option<&str>) -> (u16, String) {
    let r = respond_notes(
        store,
        Some(TOKEN),
        query,
        HttpIn {
            method,
            path: PATH,
            token: None,
            content_type: None,
            body: b"",
        },
        now(),
    )
    .await;
    (r.status, r.body)
}

#[test]
fn the_contracts_accept_the_examples_and_reject_what_they_do_not_define() {
    let d = validator("journal_note.v1.schema.json", Some("/$defs/draft"));
    let n = validator("journal_note.v1.schema.json", None);
    assert_valid(&d, &draft());
    let mut note = draft();
    note["written_at"] = json!("2026-11-30T18:04:05.123456Z");
    assert_valid(&n, &note);
    assert!(!d.is_valid(&note), "el borrador no lleva la hora");
    let with = |k: &str, v: Value| {
        let mut x = draft();
        x[k] = v;
        x
    };
    for bad in [
        with("id", json!("0F8FAD5B-D9CB-469F-A165-70867728950E")),
        with("followed_plan", json!("maybe")),
        with("what_happened", json!("")),
        with("what_happened", json!(" con espacio")),
        with("what_happened", json!("con\ttab")),
        with("what_happened", json!("x".repeat(1001))),
        with("what_to_change", json!("termina en salto\n")),
        with("extra", json!(1)),
    ] {
        assert!(!d.is_valid(&bad), "{bad}");
        // y el motor rechaza lo mismo
        let parsed: Result<NoteDraft, _> = serde_json::from_value(bad.clone());
        assert!(
            parsed.is_err() || parsed.unwrap().validate().is_err(),
            "{bad}"
        );
    }
    assert!(d.is_valid(&with("what_to_change", json!(""))));
    assert!(d.is_valid(&with("what_happened", json!("ñ".repeat(1000)))));
    let page = validator("gateway_journal_notes.v1.schema.json", None);
    assert_valid(&page, &json!({ "notes": [note], "limit": 100 }));
    assert!(!page.is_valid(&json!({ "notes": [], "limit": 0 })));
}

#[tokio::test]
async fn post_saves_the_note_with_the_engine_time_and_get_returns_it() {
    let store = Fake::default();
    let (status, body) = post_json(&store, &draft()).await;
    assert_eq!(status, 201, "{body}");
    let saved: Value = serde_json::from_str(&body).unwrap();
    assert_valid(&validator("journal_note.v1.schema.json", None), &saved);
    // la hora la pone el motor, en UTC y truncada a microsegundos como en PostgreSQL
    assert_eq!(saved["written_at"], json!("2026-11-30T18:04:05.123456Z"));
    assert_eq!(saved["what_happened"], draft()["what_happened"]);

    let (status, body) = get(&store, "GET", None).await;
    assert_eq!(status, 200);
    let page: Value = serde_json::from_str(&body).unwrap();
    assert_valid(
        &validator("gateway_journal_notes.v1.schema.json", None),
        &page,
    );
    assert_eq!(page["limit"], json!(DEFAULT_LIMIT));
    assert_eq!(page["notes"], json!([saved]));
}

#[tokio::test]
async fn posting_the_same_note_twice_does_not_duplicate_it_and_a_different_one_conflicts() {
    let store = Fake::default();
    assert_eq!(post_json(&store, &draft()).await.0, 201);
    let (status, body) = post_json(&store, &draft()).await;
    assert_eq!(status, 200, "{body}");
    let mut other = draft();
    other["followed_plan"] = json!("no");
    let (status, _) = post_json(&store, &other).await;
    assert_eq!(status, 409);
    assert_eq!(store.notes.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn writes_need_the_token_json_and_a_bounded_body() {
    let store = Fake::default();
    let body = draft().to_string();
    let json_ct = Some("application/json");
    assert_eq!(post(&store, None, json_ct, body.as_bytes()).await.0, 403);
    assert_eq!(
        post(&store, Some("otro"), json_ct, body.as_bytes()).await.0,
        403
    );
    assert_eq!(
        post(&store, Some(TOKEN), Some("text/plain"), body.as_bytes())
            .await
            .0,
        415
    );
    let big = vec![b' '; MAX_NOTE_BODY + 1];
    assert_eq!(post(&store, Some(TOKEN), json_ct, &big).await.0, 413);
    // sin token configurado en el gateway, la escritura está apagada
    let r = respond_notes(
        &store,
        None,
        None,
        HttpIn {
            method: "POST",
            path: PATH,
            token: Some(TOKEN),
            content_type: json_ct,
            body: body.as_bytes(),
        },
        now(),
    )
    .await;
    assert_eq!(r.status, 403);
    // nada de eso llegó a la base
    assert_eq!(*store.writes.lock().unwrap(), 0);
}

#[tokio::test]
async fn an_invalid_note_is_422_and_never_reaches_the_store() {
    let store = Fake::default();
    let mut padded = draft();
    padded["what_happened"] = json!("  ");
    let mut extra = draft();
    extra["written_at"] = json!("2020-01-01T00:00:00Z");
    for bad in [padded, extra, json!({ "id": ID }), json!("no es un objeto")] {
        let (status, body) = post_json(&store, &bad).await;
        assert_eq!(status, 422, "{bad} → {body}");
    }
    let (status, _) = post(&store, Some(TOKEN), Some("application/json"), b"{").await;
    assert_eq!(status, 422);
    assert_eq!(*store.writes.lock().unwrap(), 0);
}

#[tokio::test]
async fn get_takes_only_a_valid_limit_and_other_methods_are_refused() {
    let store = Fake::default();
    for (method, query, status) in [
        ("GET", Some("limit=5"), 200),
        ("GET", Some("limit=500"), 200),
        ("GET", Some("limit=0"), 400),
        ("GET", Some("limit=501"), 400),
        ("GET", Some("before=x"), 400),
        ("DELETE", None, 405),
        ("PUT", None, 405),
    ] {
        assert_eq!(
            get(&store, method, query).await.0,
            status,
            "{method} {query:?}"
        );
    }
    assert_eq!(store.asked.lock().unwrap().as_slice(), [5, 500]);
    assert!(is_journal_route(PATH) && is_notes_route(PATH));
    assert!(!is_notes_route("/api/v1/journal"));
}

#[tokio::test]
async fn a_database_error_does_not_leak() {
    let store = Fake {
        fail: true,
        ..Fake::default()
    };
    assert_eq!(
        get(&store, "GET", None).await,
        (500, "error interno".into())
    );
    assert_eq!(
        post_json(&store, &draft()).await,
        (500, "error interno".into())
    );
}
