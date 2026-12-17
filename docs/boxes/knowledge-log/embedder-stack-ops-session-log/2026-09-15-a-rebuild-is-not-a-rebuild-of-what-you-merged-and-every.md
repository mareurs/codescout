---
kind: entry
status: done
title: A rebuild is not a rebuild of what you merged, and every signal except behaviour says it is
closed: 2026-12-17
created: 2026-09-15
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-6 — A rebuild is not a rebuild of what you merged, and every signal except behaviour says it is

**Valid:** dated 2026-09-15

**Observed:** 2026-09-15. After PR #20 merged to `origin/experiments` at 13:22, the operator ran `cargo rb` at 14:08 and `/mcp` to pick up the fix. **The binary did not contain it.** At 14:08 local `HEAD` was `8c217e1a`, and `git merge-base --is-ancestor cbbfb7be 8c217e1a` is false — the local checkout was 5 commits behind origin at that instant (`8c217e1a..17c9a338`; the figure read **15** until 2026-09-15 and was simply wrong, caught by sessionId `f0b1a4c7-e991-4478-bf22-b088483b6821`, who also measured **7** against `506924f2` — a different comparand, and correct for its own question. A bare count with no comparand is what made two right answers look like a disagreement), carrying peers' uncommitted work, so `cargo rb` compiled a tree three minutes short of the reconciling push that landed at 14:11.

**Every available signal said the rebuild was current.** `cargo rb` exited 0. The binary's mtime updated. `~/.cargo/bin/codescout` resolved correctly through the symlink. `codescout --version` returned `0.15.0` — unchanged by the merge, so it discriminated nothing. `codescout doc --help` succeeded, which only proves the librarian is compiled in, not which schema it carries. Nothing anywhere reported "you built a tree that does not contain what you merged."

**What actually settled it — a BEHAVIOURAL probe, not an inspection.** Point the binary at a scratch catalog and read what schema it writes:

```
LIBRARIAN_DB=<scratch> codescout doc find --kind tracker
-> schema version written: 12; creates v1 artifact_vec: YES  => pre-v13 binary
```

After a second `cargo rb` on the reconciled tree (`HEAD` = `506924f2`): `13`, no v1 table. That is a one-command discriminator and it is the only check that answered the question.

**The inspection route failed, and its failure is the instructive half.** `strings ~/.cargo/bin/codescout | grep -c 'DROP TABLE IF EXISTS artifact_vec'` returned **0** — the correct verdict, reached by a method that did not establish it. The control proves that much: `LIBRARIAN_ARTIFACT_VEC_MIGRATE` also returned **0** on that binary, and that constant exists in *both* pre- and post-PR source, so the probe was under-reporting regardless of which answer it gave.

**NARROWED 2026-09-15 by sessionId `f0b1a4c7-e991-4478-bf22-b088483b6821`, who ran the control I did not.** This entry first explained the 0 as *"Rust merges literals into large `.rodata` blobs, so a line-oriented search over a release binary cannot express the question."* That is **wrong as a general claim**. On the post-rebuild binary both `LIBRARIAN_ARTIFACT_VEC_MIGRATE` and `rebuilding artifact_vec_v2 at new dimension` are **found, 1 hit each** — verified here independently, and identical under `strings`, `strings -a` and `strings -n 6` (`-a` and the default emit the same 372,081 lines on this file, so the flag is not the variable either).

**Why the difference cannot be attributed, which is itself the finding.** The two binaries differ in content *and* in feature set — 65,061,280 bytes with `local-embed` then, 42,560,784 without it now — and **the 62 MB binary no longer exists**, overwritten by the rebuild. So the original 0 is **not reproducible**, and "the build merged those literals differently" and "my probe was flawed in a way I can no longer reconstruct" are both live explanations. Recording that rather than picking the flattering one.

**The correct claim is the peer's, and it is sharper than the original:** a method whose reliability varies per build is **worse than one reliably broken**, because nothing tells you which regime you are in — a **0 is uninterpretable, a 1 is sound**. Asymmetric, not absent. The standing instruction is unchanged and is the reason this entry exists: **ask the binary what it does, not what it is.**

**Same shape one step later — and the second half of this paragraph was WRONG until 2026-09-15, which makes it the third instance rather than the second.** Verifying `local-embed` had actually left a subsequent build, `strings` reported `onnxruntime: 7` — merged-blob hits saying nothing about linkage. I then ran `ldd`, called it *"the decisive test"*, read `no onnxruntime in the link map`, and concluded the feature was gone.

**`ldd` cannot answer that question.** `crates/codescout-embed/Cargo.toml:18` declares `local-embed` as a **static prebuilt ONNX Runtime** (`fastembed/ort-download-binaries-native-tls`); the dynamic variant is a *separate* feature, `local-embed-dynamic`, used only on windows-gnu. A statically linked runtime appears in no link map, so `ldd` returns the same empty result whether the feature is in or out — a **one-directional instrument presented as decisive**, which is precisely the defect the `strings` half of this entry is about. I could not even compare against the previous binary, since it had already been overwritten.

The conclusion survives, on evidence that does discriminate: the **62 MB -> 40 MB** drop, which is exactly what removing a statically linked runtime costs. The right answer, reached by an instrument that could not reach it, rescued by one that could.

So: three probes in one session (`strings` twice, `ldd` once), each returning a plausible result none of them established, and each corrected only by a control or a second instrument. Found while auditing a *peer's* bug file about the `strings` half — not by re-reading my own entry, which I had already revised twice.

**The instrument-level defect is filed separately and is NOT this entry**, because the two have different readers: [`docs/issues/archive/2026-09-15-probes-recommends-strings-to-settle-a-binarys-contents-and-a-miss-proves-nothing.md`](../issues/archive/2026-09-15-probes-recommends-strings-to-settle-a-binarys-contents-and-a-miss-proves-nothing.md) (`b3020ef780a456ee`) covers `docs/PROBES.md`:180 offering inspection as co-equal to a behavioural probe. **That is the recommendation site; this is the incident.** A reader deciding how to verify a binary consults PROBES.md and never opens a session log, which is why recording the lesson here would not have reached them — § *Observer Blindness* position 3.

**Two sub-kinds inside that family, and the distinction is worth carrying:** `strings`' blindness is **contingent** — measured per-BUILD, 0 on the 65 MB binary and 1 on the 42 MB one for a control string present in both source versions, so you cannot know which regime you are in. `ldd`'s is **structural** — a statically linked runtime appears in no link map, by design, always. The second is worse in that it is never right for this question, and better in that it is knowable in advance from `Cargo.toml` alone. A reader told only *"strings is unreliable"* reaches for `ldd` and lands on the worse one.

**Cost:** one wasted rebuild plus a reconnect, and a window in which the operator believed the WAL-backup fix was live when it was not — so any dimension migration firing in that window would still have taken the broken `fs::copy` backup. Nothing indicates one did (`artifact_vec_v2` intact at 768 dims, 61,489 vectors).

**Why it belongs beside `F-5`, not folded into it.** `F-5` is a *ledger* allocator reading a stale local tree; this is a *compiler* reading one. Same class — an instrument correctly reading a tree that is older than the fact, and reporting success — reached through two unrelated subsystems. Both were caused by the same underlying condition (local behind origin on a shared checkout) and neither names it.

**Narrowest seam for a mechanism:** `cargo rb` is an alias in `.cargo/config.toml` and cannot run a precondition. A `scripts/rb.sh` wrapper could refuse, or warn, when `git rev-list --count HEAD..@{upstream}` is non-zero — the same shape as `gate.sh` wrapping the four gate commands, and the same argument for it (§ *Observer Blindness* position 3: make the correct path end in a safe state). Until then, the standing instruction is the probe above: **after any rebuild you are relying on, ask the binary what it does, not what it is.**

**SHARPENED 2026-09-15, same day, by the first use of this entry — and it corrects a reading this entry invites.** The text above lists "the binary's mtime updated" among the signals that misled, which a reader can easily invert into *check that mtime moved*. That check produces a FALSE ALARM. Asked to verify a later rebuild, mtime was **unchanged** (`14:54:32`, read at `15:25`) — and the binary was **correct**: `git log --since=@<binary mtime> -- '*.rs' 'Cargo.toml' 'Cargo.lock'` returned **0** commits and the tree held no uncommitted Rust, so `cargo` had nothing to relink and skipped the write. The behavioural probe confirmed schema 13.

So mtime is uninformative in **both** directions, and that is strictly stronger than the original claim:

| mtime | content | when |
|---|---|---|
| **updated** | **stale** | built from a tree behind origin (the 14:08 case above) |
| **unchanged** | **current** | nothing to rebuild; cargo correctly no-ops (the 15:25 case) |

A session trusting mtime gets a false negative in the first row and a false positive in the second. The two checks that *do* discriminate are the ones to run: `git log --since=@<binary mtime>` over `*.rs` + manifests for whether a rebuild was even owed, and the scratch-`LIBRARIAN_DB` schema probe for what the binary actually does. Neither is about the file's metadata.

**Status:** open.

**Index row:** | F-6 | 2026-09-15 | high | build-provenance | open | A rebuild is not a rebuild of what you merged — `cargo rb` on a tree behind origin exits 0, updates mtime, and ships the old binary |

## Closed

Swept 2026-12-17 (D16). scripts/rb.sh fetches, refuses when behind origin and warns on uncommitted Rust (tests/rb-guard.sh); the strings bug b3020ef780a456ee is fixed.
