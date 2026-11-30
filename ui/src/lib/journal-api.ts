/**
 * El Diario desde el gateway (#615, #616, #923):
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/journal` | `gateway_journal.v1`: propuestas de paper con su resultado simulado |
 * | `GET /api/v1/journal/notes` | `gateway_journal_notes.v1`: las notas, de la más nueva a la más vieja |
 * | `POST /api/v1/journal/notes` | `journal_note.v1#/$defs/draft` → `journal_note.v1` |
 *
 * Las notas son texto libre de la persona (herramienta `tool.journal_notes`, lección 3.4); el `POST`
 * lleva el token anti-CSRF que agrega el proxy o la cookie de la UI servida por el gateway.
 *
 * Lo guarda el runner de paper del motor (spec §15b) y el gateway lo devuelve tal cual, de la señal
 * más nueva a la más vieja. La UI no calcula nada: muestra lo que llega. Sin gateway no hay datos
 * de ejemplo.
 */
import type { Outcome } from '@/lib/backtest-contracts'
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'
import { request } from '@/lib/paper-api'
import type { Proposal } from '@/mocks'

/** Una entrada de `gateway_journal.v1`: la propuesta y su resultado simulado, o null. */
export type JournalEntry = { proposal: Proposal; outcome: Outcome | null }

/** `contracts/gateway_journal.v1`. */
export type JournalPage = { entries: JournalEntry[]; limit: number }

export async function fetchJournal(signal?: AbortSignal): Promise<JournalPage> {
  const res = await fetch('/api/v1/journal', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as JournalPage
}

export const useJournal = () => useRemote('journal', fetchJournal, REFRESH_MS)

/** `journal_note.v1` `followed_plan`: ¿seguí el plan? */
export type FollowedPlan = 'yes' | 'partly' | 'no'

/** `journal_note.v1` `$defs/draft`: lo que manda la UI (la hora la pone el motor). */
export type NoteDraft = {
  id: string
  followed_plan: FollowedPlan
  what_happened: string
  what_to_change: string
}

/** `contracts/journal_note.v1`. */
export type JournalNote = NoteDraft & { written_at: string }

/** `contracts/gateway_journal_notes.v1`. */
export type NotesPage = { notes: JournalNote[]; limit: number }

/** Largo máximo de cada texto (`maxLength` del contrato). */
export const NOTE_MAX_CHARS = 1000

export const fetchNotes = (signal?: AbortSignal) =>
  request<NotesPage>('/api/v1/journal/notes', { signal })

/** `nonce` nuevo: vuelve a pedir las notas (después de guardar una). */
export const useNotes = (nonce: number) => useRemote('journal-notes', fetchNotes, undefined, nonce)

/** Guarda una nota. Mandar la misma dos veces no la duplica (el id lo elige la UI). */
export const saveNote = (draft: NoteDraft) =>
  request<JournalNote>('/api/v1/journal/notes', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(draft),
  })
