//! Rutas del Diario de la UI (#615, #923):
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/journal[?limit=<n>]` | `gateway_journal.v1` |
//! | `GET /api/v1/journal/notes[?limit=<n>]` | `gateway_journal_notes.v1` |
//! | `POST /api/v1/journal/notes` | `journal_note.v1` `$defs/draft` → `journal_note.v1` |
//!
//! `GET /api/v1/journal` lee lo que guardó el runner de paper en el diario (spec §15b): las
//! propuestas con `source = paper` y su resultado simulado, de la señal más nueva a la más vieja.
//! Los montos y el resultado los calculó el motor al guardarlos; el gateway los devuelve tal cual,
//! no calcula nada ni envía órdenes.
//!
//! Las notas (#923, herramienta `tool.journal_notes`) son texto libre de la persona: el gateway
//! valida la forma del contrato y las guarda en `journal_notes` (solo agregar), en su propia
//! transacción de escritura y con las mismas guardas que toda escritura (`paper::write_guard`:
//! token anti-CSRF, `application/json` y tamaño). El candado de la Academia lo aplica la UI, como
//! el de las demás herramientas.

use std::future::Future;

use cfds_journal::Source;
use cfds_journal::curve::RunTrade;
use cfds_journal::notes::{JournalNote, NoteDraft};
use cfds_journal::pg::{JournalError, PgJournal, Recorded};
use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::Reply;
use crate::paper::{HttpIn, write_guard};

const JOURNAL: &str = "/api/v1/journal";
const NOTES: &str = "/api/v1/journal/notes";

/// Tope del body de `POST /api/v1/journal/notes`: dos textos de 1000 caracteres (hasta 4 bytes
/// cada uno, más escapes de JSON) y el resto de los campos. Sale del contrato, no es un ajuste.
pub const MAX_NOTE_BODY: usize = 16 * 1024;

/// Entradas sin `?limit`.
pub const DEFAULT_LIMIT: u32 = 100;
/// El máximo que acepta `?limit` (el mismo tope de `gateway_journal.v1`).
pub const MAX_LIMIT: u32 = 500;

/// De dónde sale el diario. En producción, PostgreSQL.
pub trait JournalSource: Sync {
    /// Ver [`PgJournal::source_trades`] con [`Source::Paper`].
    fn paper_trades(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<RunTrade>, String>> + Send;
}

impl JournalSource for PgJournal {
    async fn paper_trades(&self, limit: u32) -> Result<Vec<RunTrade>, String> {
        self.source_trades(Source::Paper, i64::from(limit))
            .await
            .map_err(|e| e.to_string())
    }
}

/// Cómo terminó guardar una nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteWrite {
    /// Nueva.
    Inserted(JournalNote),
    /// Ese id ya estaba con el mismo contenido: la guardada.
    Unchanged(JournalNote),
    /// Ese id ya estaba con otro contenido.
    Conflict,
}

/// Dónde viven las notas del Diario. En producción, PostgreSQL.
pub trait NoteStore: Sync {
    /// Ver [`PgJournal::notes`].
    fn notes(&self, limit: u32) -> impl Future<Output = Result<Vec<JournalNote>, String>> + Send;
    /// Ver [`PgJournal::record_note`]. `draft` ya está validado.
    fn record_note(
        &self,
        draft: NoteDraft,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<NoteWrite, String>> + Send;
}

impl NoteStore for PgJournal {
    async fn notes(&self, limit: u32) -> Result<Vec<JournalNote>, String> {
        PgJournal::notes(self, i64::from(limit))
            .await
            .map_err(|e| e.to_string())
    }

    async fn record_note(&self, draft: NoteDraft, now: DateTime<Utc>) -> Result<NoteWrite, String> {
        match PgJournal::record_note(self, draft, now).await {
            Ok((note, Recorded::Inserted)) => Ok(NoteWrite::Inserted(note)),
            Ok((note, Recorded::Unchanged)) => Ok(NoteWrite::Unchanged(note)),
            Err(JournalError::Conflict { .. }) => Ok(NoteWrite::Conflict),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// `contracts/gateway_journal_notes.v1`.
#[derive(Debug, Serialize)]
pub struct NotesPage {
    pub notes: Vec<JournalNote>,
    pub limit: u32,
}

/// `contracts/gateway_journal.v1`.
#[derive(Debug, Serialize)]
pub struct JournalPage {
    pub entries: Vec<RunTrade>,
    pub limit: u32,
}

/// `true` si la ruta es de este módulo.
pub fn is_journal_route(path: &str) -> bool {
    path == JOURNAL || path == NOTES
}

/// `true` si es la ruta de las notas (la única que puede escribir: necesita el body).
pub fn is_notes_route(path: &str) -> bool {
    path == NOTES
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// `Ok(DEFAULT_LIMIT)` sin parámetros; `Ok(n)` con `limit=<n>` en `1..=MAX_LIMIT` y nada más.
fn limit_param(query: Option<&str>) -> Result<u32, ()> {
    let Some(q) = query.filter(|q| !q.is_empty()) else {
        return Ok(DEFAULT_LIMIT);
    };
    match q.split_once('=') {
        Some(("limit", v))
            if !v.is_empty() && v.len() <= 3 && v.bytes().all(|b| b.is_ascii_digit()) =>
        {
            let n: u32 = v.parse().map_err(|_| ())?;
            if (1..=MAX_LIMIT).contains(&n) {
                Ok(n)
            } else {
                Err(())
            }
        }
        // Un parámetro desconocido, repetido o inválido es un pedido mal armado.
        _ => Err(()),
    }
}

fn json<T: Serialize>(status: u16, v: &T) -> Reply {
    match serde_json::to_string(v) {
        Ok(body) => Reply {
            status,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: no se pudo serializar el diario: {e}");
            text(500, "error interno")
        }
    }
}

/// Atiende `/api/v1/journal/notes`. `token` es el token local esperado (`None`: escritura
/// apagada); `query` solo vale en `GET`.
pub async fn respond_notes<S: NoteStore>(
    store: &S,
    token: Option<&str>,
    query: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    if req.path != NOTES {
        return text(404, "ruta desconocida");
    }
    match req.method {
        "GET" => {
            let Ok(limit) = limit_param(query) else {
                return text(400, "el único parámetro es ?limit=<n>, entre 1 y 500");
            };
            match store.notes(limit).await {
                Ok(notes) => json(200, &NotesPage { notes, limit }),
                Err(e) => {
                    eprintln!("gateway: notas del diario: {e}");
                    text(500, "error interno")
                }
            }
        }
        "POST" => {
            if let Some(refused) = write_guard(token, &req, MAX_NOTE_BODY) {
                return refused;
            }
            if query.is_some_and(|q| !q.is_empty()) {
                return text(400, "POST no lleva parámetros");
            }
            let draft: NoteDraft = match serde_json::from_slice(req.body) {
                Ok(d) => d,
                Err(e) => return text(422, &format!("la nota no cumple journal_note.v1: {e}")),
            };
            if let Err(e) = draft.validate() {
                return text(422, &format!("la nota no cumple journal_note.v1: {e}"));
            }
            match store.record_note(draft, now).await {
                Ok(NoteWrite::Inserted(note)) => json(201, &note),
                Ok(NoteWrite::Unchanged(note)) => json(200, &note),
                Ok(NoteWrite::Conflict) => text(
                    409,
                    "ya hay una nota con ese id y otro contenido: las notas no se reescriben",
                ),
                Err(e) => {
                    eprintln!("gateway: guardar nota del diario: {e}");
                    text(500, "error interno")
                }
            }
        }
        _ => text(405, "solo GET o POST"),
    }
}

/// Atiende la ruta del diario de paper. Solo `GET`.
pub async fn respond_journal<S: JournalSource>(
    source: &S,
    method: &str,
    path: &str,
    query: Option<&str>,
) -> Reply {
    if path != JOURNAL {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: el diario es de solo lectura");
    }
    let Ok(limit) = limit_param(query) else {
        return text(400, "el único parámetro es ?limit=<n>, entre 1 y 500");
    };
    let entries = match source.paper_trades(limit).await {
        Ok(e) => e,
        Err(e) => {
            eprintln!("gateway: diario de paper: {e}");
            return text(500, "error interno");
        }
    };
    json(200, &JournalPage { entries, limit })
}
