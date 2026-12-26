---
kind: entry
status: blocked
title: '`trackers apply` derives `closed` from git blame and `created` from the earliest stated date, and `check` shows neither value'
created: 2026-11-27
entry_kind: friction
log:
- '2026-11-27 open created codescout:dfa4dc75-9d90-4fe6-8335-ab8f20db6a07'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-17 edited:title codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether trackers check prints each derived date with its source
status_since: 2026-12-17
---

**What happened:** I migrated a 16-record tracker (`sp-opened-questions-registry`, report-poc, no index rows) with `codescout trackers apply`. It exited 0 and `check` said `clean: true`. When I read the frontmatter of the new entries, two date fields were wrong, and nothing in the output said so.

- `closed` is the day of the run, not the day the text states. Seven terminal entries got `closed: 2026-11-27` or `2026-11-28`. Their text states 2026-09-22 (answered), 2026-09-24 (answered), 2026-10-11 (withdrawn), 2026-10-14 (answered, three entries) and 2026-10-26 (withdrawn). The status label even carries the date: `answered 2026-09-24`, `⛔ withdrawn 2026-10-26`. `status_since` was right on all of them.
- `created` is the earliest date in the record text, not the date the record was filed. `Q-11` states three dates: 2026-10-11 twice and 2026-08-05 once. The last one belongs to a record it cites. `apply` took 2026-08-05. The text says "the day it was filed" and `git blame` on its heading says 2026-10-11.
- `check` lists `review.derived_dates` as names only, for example `"Q-8: closed"`. It does not print the value or say where it came from. A reviewer cannot tell "read from the text" from "the day of the run" without opening each entry.

The same happened the day before on two other trackers, and I did not catch it then.

- `sections-3-5-data-doc-session-log`: four terminal entries had `closed: 2026-11-27`, and a fifth had `2026-09-09` where its Status line says "declined 2026-09-08".
- `readiness-uat-feedback`: 13 of 17 terminal entries had `closed` set to the day of the migration, and 4 had `2026-11-11`. For two of the four (`RU-7`, `RU-18`) that is the git date of the `status_note` line; I did not check the other two.

In the `RU` case the true date was in the old frontmatter, in `status_note` (for example `fixed (pushed 2026-10-02, `35dd2b61`) via RU-9`). `apply` listed that key with its value under `review.dropped`, so the date was on screen. I read the list as "keys that do not matter". But no mapping key can turn a frontmatter value into `closed` or `created`: `columns` reads index rows only, and the manual says so. The only way to keep the date is one `overrides.<token>.closed` per record.

The command was `codescout trackers apply <mapping> --project <repo> --json`, then `codescout trackers check <mapping> --project <repo> --json`. The mapping had `status_source = "body_label"`.

**What I did:** For the registry I stopped before the commit, restored what `apply` wrote by exact names, and ran it again with `overrides.<token>.closed` and `overrides.<token>.created`. Then I read every entry's `closed` against its text.

The entries of the two earlier migrations were already committed, and no verb can correct them: `close` refuses an entry that is already closed, and `edit` sets only a non-terminal status and declared fields. So I edited the `closed:` line of 22 entry files by hand (one line each, 17 `RU` entries and 5 from the §3–5 log), and `codescout box <key> check` reported no findings on both collections. The dates came from `status_note` or from the text. For three entries the text gives none (`RU-20`, and `F-7` of the §3–5 log) or gives a partial one (`RU-10`), and I used the git date of the status line.

**Worth keeping:** After `apply`, compare `created`, `closed` and `status_since` of every terminal entry with its text before you commit. `derived_dates` is a list of names, not values. A better tool would print each derived value with its source (text, blame, or day of the run), or would read a date that sits in the status label before it falls back to today. This is the same class as [[2026-11-24-codescout-box-bugs-add-stamps-today-on-the-key-created-and]], which is `box add`; here it is `trackers apply`.

Two asks for the tool. First, a mapping key that reads a date from a frontmatter key, for example `closed_from = "status_note"`, or at least a `review` line that says which `dropped` keys hold a date. Second, a verb that sets `closed` on an entry that is already closed, so a wrong date does not need a hand edit of managed frontmatter.

## Now

Narrowed 2026-12-17: `closed` comes from a `**Closed:**` or `**Fixed:**` line, else from the newest `git blame` date of the record (`dates.rs`), not from the day of the run; a date in the status label is not read. `created` is the earliest stated date. `review.derived_dates` still lists names without values (`plan.rs`). The skill now says to compare and override (`SKILL.md` Step 3). Waits on the operator: whether `check` should print the value and its source.
