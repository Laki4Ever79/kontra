# Progress

| Milestone | Status |
|---|---|
| M0 toolchain | done (`docs/toolchain.md`) |
| M0b seeded bug list | done, commit `12e5732` (34 entries; committed before any target contract) |
| M1 core, macros, extractor, ck, harness, ringbuf | done (pending final branch review) |
| M1b preemption explorer | not started |
| M2 SHT40 simulator + driver | not started |
| M3 effects | not started |
| M4 deep (Kani) | not started |
| M5 seeded-bug suite + control | not started |
| M6 QEMU + typed registers | not started |

## Current step
M1 done. Next: decide on the content-contract gap below, then write the plan for M1b (preemption explorer).

## M1 results (2026-12-13)
- `ck` passes on `ringbuf`: contracts 4 ms, build 0.5 s, tests 1.3 s; full run after a touch 1.3-1.6 s (budget 10 s).
- Feature off: `ringbuf` builds for riscv32imc `no_std` (zero cost).
- Annotation burden: ~40 contract lines for ~70 code lines.
- Weakening guard: deleting `pop#ensures.3` gives `NEEDS_REVIEW contract_removed` naming the clause.
- **Seeded wrap bug (`% CAP` dropped in `push`): contracts MISSED it.** The contract-only sequence test
  (768 runs, CAP 1/3/8) recorded no violation; only plain example assertions in `tests/basic.rs` caught it.
  Cause: contracts pin the front byte and the length, not the bytes behind the front, and the buggy push
  drops the byte silently (`get_mut` returns None).
- **Fix (user decision): `#[pure] fn get(i)` (i-th oldest); `push`/`push_slice` ensure the last byte is the
  one written.** Re-seeding the same bug now fails `push#ensures.5` (tests tier). Contracts only see what
  they state: bytes in the middle of a slice are still unchecked (would need ghost state or a quantifier
  over `old` contents).
- Finding: contract ids are positional (`ensures.N`). Inserting a clause renumbers the rest and the guard
  reports every later clause as changed. Workaround: append new clauses; better: content-based ids (M1b+).

## Open findings
- Purity of functions called in contracts is trusted via `#[pure]` until M3; each `#[pure]` is recorded in
  `kontra.lock` as trust.
- FIFO order of `ringbuf` is not expressible without ghost state (`#[ghost]` is later).
- EmbedEvalC (named in the spec as a bug source) could not be found; not cited.
- The Bash guard is a text match: it also blocks harmless commands that merely mention the approve command or
  a protected path next to a write verb (e.g. writing docs through a heredoc). Use the Write tool for docs.
