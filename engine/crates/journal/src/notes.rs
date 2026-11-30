//! Notas del Diario (`contracts/journal_note.v1`, #923): la herramienta `tool.journal_notes` que
//! abre la lección 3.4 de la Academia. Después de un ejercicio, la persona escribe tres líneas:
//! ¿seguí el plan?, ¿qué pasó?, ¿qué cambio?
//!
//! Texto libre: el motor no lo interpreta ni calcula nada con él. Solo valida la forma del contrato
//! y guarda (`pg`, tabla `journal_notes`, solo agregar). El id lo elige la UI, así que mandar la
//! misma nota dos veces no la duplica.

use cfds_core::candle::utc_z;
use chrono::{DateTime, SubsecRound, Utc};
use serde::{Deserialize, Serialize};

/// Largo máximo de cada texto, en caracteres Unicode (`maxLength` del contrato).
pub const MAX_TEXT_CHARS: usize = 1000;

/// ¿Seguí el plan?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowedPlan {
    Yes,
    Partly,
    No,
}

impl FollowedPlan {
    pub fn as_str(self) -> &'static str {
        match self {
            FollowedPlan::Yes => "yes",
            FollowedPlan::Partly => "partly",
            FollowedPlan::No => "no",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "yes" => Some(FollowedPlan::Yes),
            "partly" => Some(FollowedPlan::Partly),
            "no" => Some(FollowedPlan::No),
            _ => None,
        }
    }
}

/// El pedido de la UI (`journal_note.v1` `$defs/draft`): la nota sin la hora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteDraft {
    pub id: String,
    pub followed_plan: FollowedPlan,
    pub what_happened: String,
    pub what_to_change: String,
}

/// Una nota guardada (`journal_note.v1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalNote {
    pub id: String,
    pub followed_plan: FollowedPlan,
    pub what_happened: String,
    pub what_to_change: String,
    #[serde(with = "utc_z")]
    pub written_at: DateTime<Utc>,
}

/// Por qué un borrador no cumple el contrato.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoteInvalid {
    #[error("id tiene que ser un UUID en minúsculas")]
    Id,
    #[error("{0}: vacío")]
    Empty(&'static str),
    #[error("{0}: más de 1000 caracteres")]
    TooLong(&'static str),
    #[error("{0}: espacios al principio o al final")]
    Padded(&'static str),
    #[error("{0}: caracteres de control (solo se acepta el salto de línea)")]
    Control(&'static str),
}

fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
        })
}

/// Lo que el contrato (y `\s` de JavaScript) cuenta como espacio.
fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn check_text(field: &'static str, s: &str, required: bool) -> Result<(), NoteInvalid> {
    if s.is_empty() {
        return if required {
            Err(NoteInvalid::Empty(field))
        } else {
            Ok(())
        };
    }
    if s.chars().count() > MAX_TEXT_CHARS {
        return Err(NoteInvalid::TooLong(field));
    }
    if s.starts_with(is_space) || s.ends_with(is_space) {
        return Err(NoteInvalid::Padded(field));
    }
    if s.chars()
        .any(|c| (c < '\u{20}' && c != '\n') || c == '\u{7f}')
    {
        return Err(NoteInvalid::Control(field));
    }
    Ok(())
}

impl NoteDraft {
    /// Las reglas de `journal_note.v1` que serde no chequea.
    pub fn validate(&self) -> Result<(), NoteInvalid> {
        if !is_uuid(&self.id) {
            return Err(NoteInvalid::Id);
        }
        check_text("what_happened", &self.what_happened, true)?;
        check_text("what_to_change", &self.what_to_change, false)
    }

    /// La nota con la hora en que la guarda el motor, truncada a microsegundos (lo que guarda
    /// PostgreSQL), para que la respuesta sea igual a lo que se lee después.
    pub fn at(self, written_at: DateTime<Utc>) -> JournalNote {
        JournalNote {
            id: self.id,
            followed_plan: self.followed_plan,
            what_happened: self.what_happened,
            what_to_change: self.what_to_change,
            written_at: written_at.trunc_subsecs(6),
        }
    }
}

impl JournalNote {
    /// `true` si es la misma nota que `draft` (la hora no cuenta: es la del primer guardado).
    pub fn same_content(&self, draft: &NoteDraft) -> bool {
        self.id == draft.id
            && self.followed_plan == draft.followed_plan
            && self.what_happened == draft.what_happened
            && self.what_to_change == draft.what_to_change
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> NoteDraft {
        NoteDraft {
            id: "0f8fad5b-d9cb-469f-a165-70867728950e".into(),
            followed_plan: FollowedPlan::Partly,
            what_happened: "Entré antes de que cerrara la vela.\nEl stop estaba bien.".into(),
            what_to_change: String::new(),
        }
    }

    #[test]
    fn a_valid_draft_passes_and_what_to_change_may_be_empty() {
        assert_eq!(draft().validate(), Ok(()));
    }

    #[test]
    fn rejects_ids_that_are_not_lowercase_uuids() {
        for id in [
            "",
            "0F8FAD5B-D9CB-469F-A165-70867728950E",
            "0f8fad5b-d9cb-469f-a165-70867728950",
            "0f8fad5bxd9cb-469f-a165-70867728950e",
            "../../etc/passwd",
        ] {
            let d = NoteDraft {
                id: id.into(),
                ..draft()
            };
            assert_eq!(d.validate(), Err(NoteInvalid::Id), "{id}");
        }
    }

    #[test]
    fn what_happened_is_required_trimmed_and_bounded() {
        let with = |s: &str| NoteDraft {
            what_happened: s.into(),
            ..draft()
        };
        assert_eq!(
            with("").validate(),
            Err(NoteInvalid::Empty("what_happened"))
        );
        assert_eq!(
            with(" algo").validate(),
            Err(NoteInvalid::Padded("what_happened"))
        );
        assert_eq!(
            with("algo\n").validate(),
            Err(NoteInvalid::Padded("what_happened"))
        );
        assert_eq!(
            with("a\tb").validate(),
            Err(NoteInvalid::Control("what_happened"))
        );
        assert_eq!(
            with("a\u{7f}b").validate(),
            Err(NoteInvalid::Control("what_happened"))
        );
        // 1000 caracteres (no bytes) entran; 1001 no
        assert_eq!(with(&"ñ".repeat(1000)).validate(), Ok(()));
        assert_eq!(
            with(&"ñ".repeat(1001)).validate(),
            Err(NoteInvalid::TooLong("what_happened"))
        );
    }

    #[test]
    fn what_to_change_follows_the_same_rules_when_present() {
        let d = NoteDraft {
            what_to_change: "esperar el cierre ".into(),
            ..draft()
        };
        assert_eq!(d.validate(), Err(NoteInvalid::Padded("what_to_change")));
    }

    #[test]
    fn serializes_the_contract_shape_with_utc_z() {
        let at: DateTime<Utc> = "2026-11-30T18:04:05.123456789Z".parse().unwrap();
        let note = draft().at(at);
        let v = serde_json::to_value(&note).unwrap();
        assert_eq!(v["followed_plan"], "partly");
        assert_eq!(v["written_at"], "2026-11-30T18:04:05.123456Z");
        assert!(note.same_content(&draft()));
        let other = NoteDraft {
            followed_plan: FollowedPlan::No,
            ..draft()
        };
        assert!(!note.same_content(&other));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let r: Result<NoteDraft, _> = serde_json::from_value(serde_json::json!({
            "id": "0f8fad5b-d9cb-469f-a165-70867728950e", "followed_plan": "yes",
            "what_happened": "x", "what_to_change": "", "written_at": "2026-11-30T00:00:00Z"
        }));
        assert!(r.is_err());
    }
}
