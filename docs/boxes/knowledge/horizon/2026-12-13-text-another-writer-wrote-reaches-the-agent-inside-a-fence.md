---
kind: entry
status: promoted
title: Text another writer wrote reaches the agent inside a fence whose name is new in each answer
closed: 2026-12-13
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: next
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-text-that-someone-else-wrote-comes-back-inside-a-tag-the]] (the Claude pattern, validated by the operator on 2026-12-13), `docs/research/2026-07-03-untrusted-content-rule-threat-model-brief.md`, [[2026-11-25-a-30-an-obligation-delivered-inside-tool-output-is]], [[2026-11-25-a-11-the-shipped-untrusted-content-rule-lacks-an]].

## Idea

A tool answer that holds text another session or person wrote carries it inside a fence whose name is new in each answer and is given in the answer's notice. The writer of the text cannot know that name, so the text cannot close the fence or forge a trusted block. claude-artifacts does this with `<untrusted-document-...>` and an authorship notice; the harness does it for pasted text with a random id.

## What exists today

Checked 2026-12-13 at `experiments` `b0afdaa2a`:

- A data-versus-directive rule shipped as the guide topic `untrusted-content` (`893d9b0d5`, 2026-07-03; eval A-5 passed). It was pull-only, with no trigger, because "the candidate trigger is whichever surface first admits third-party text, which has not been identified" (A-30). It left the guide list in `8e6877a53` (2026-11-25); the test `untrusted_content_is_gone` (`src/tools/guide.rs:240`) keeps it out.
- The threat-model brief: the operator scoped the channel to reliability, not to closing injection; "the marker was never a boundary"; foreign-authored text (cloned repos, registered libraries) re-raises the severity.
- On 2026-12-13 `codescout box … show --full` returned a body that another session wrote, with no mark. Responses also inject "box entries anchored at …" blocks.
- A box entry records who wrote it: its `log` carries the session id of each change.

## What is missing

- The list of surfaces that return text of another writer: box entries, memories, markdown `read_file`, registered libraries, and the peer tool: `PeerTool::call` returns the peer session's result as is (`src/tools/peer.rs:87`, `client.call_tool(tool, tool_args)`), with no mark that it is data and not an approval ([[2026-12-13-a-peer-s-answer-is-data-not-an-approval-and-a-denied-action]], marked by the operator on 2026-12-13). A-30 asked for this and it was never made.
- A fence on those answers, with a name the text cannot predict. A static marker is forgeable (the brief); a name made per answer is not.
- An eval in the shape of A-5: forged-block adoption and blanket distrust, with the fence against without it.

## Costs

- IRON LAW 4, token economy: a notice and two tags on every fenced answer.
- `src/prompts/README.md` rule 11: an obligation in tool output is read and not acted on. A fence is a structure, not an obligation, but no eval shows yet that a model treats it differently.

## What would show it wrong

The A-5 eval with the fence shows no change in directive adoption or in fact use. Or the fence makes agents discard true facts from fenced text, the blanket-distrust failure of A-11.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-16
