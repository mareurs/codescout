---
id: da74151261f8cf9f
kind: convention
status: active
title: 'Lenient box verbs: read the call as meant, say what was read, refuse only what cannot be read or undone'
---

# Lenient box verbs

Decision: [`a-box-verb-does-what-the-agent-meant-and-says-what-it`](../trackers/ledgers/adr/2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it.md); rule: `CLAUDE.md`, IRON LAW 6. This page is the pattern for writing or changing the arguments of a `codescout box` verb in Rust.

## The pattern

1. The parser of the verb takes `notes: &mut Vec<String>` (or returns `(Args, Vec<String>)`). It never returns `Err` for a reading it can make.
2. Each reading pushes one line to `notes`, in the words of what was done: `` `--title` was given twice; used the last, B, and not A ``, `` `--limit` had no value; ignored ``.
3. The verb answers as it would for the clean call, then `read::with_notes(outcome, &notes, json)` puts the notes after the answer: `note:` lines in text, a `notes` array in `--json`. Reuse `with_notes`, `take_last`, `no_value_note` and `ignored_note`; do not add a second way to carry a note.
4. A call with no note prints exactly what it printed before.

## Read it, or refuse it

| Case | Read | Refuse |
|---|---|---|
| a flag given twice | keep the last, say so | |
| a flag with no value | ignore it, say so | |
| a stray word on a read | ignore it, say so, name the flags | |
| loose words after the entry of `now` or `close` | the text, the reason | |
| a flag the verb has not, on a read | ignore it, say so | |
| a flag the verb has not, on a write | | its value would be read as text and written |
| two targets, no entry, no target, an empty query, a bad date | | nothing can be read |
| content that is the point (`--text` without field, `--anchor` without target) | | the call would write the wrong thing |
| a read that finds nothing | answer with the scope, exit 0 | |

The test for a new case: is there one reading, and is a write with that reading undone by one more call? If both are yes, read it and say so. If not, refuse, and name the reading you could not choose.

## Tests

- Pin the answer and the note: one assert on the result, one on the text of the note. A test that pins only the exit code of a repair does not pin the note.
- Pin each refusal that stays, with the reason it stays.
- A test that fixes a refusal the rule no longer allows is changed, not kept: rename it, because its name says what it pins.
- Exit codes keep their contract: 2 is a refusal and nothing was written; 1 is a failure after a write.
