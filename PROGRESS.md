# Progress

| Milestone | Status |
|---|---|
| M0 toolchain | done (`docs/toolchain.md`) |
| M0b seeded bug list | done, commit `12e5732` (34 entries; committed before any target contract) |
| M1 core, macros, extractor, ck, harness, ringbuf | in progress |
| M1b preemption explorer | not started |
| M2 SHT40 simulator + driver | not started |
| M3 effects | not started |
| M4 deep (Kani) | not started |
| M5 seeded-bug suite + control | not started |
| M6 QEMU + typed registers | not started |

## Current step
M1, Task 16: write `ringbuf` API + contracts (bodies unimplemented), then stop for human review and approval.

## Open findings
- Purity of functions called in contracts is trusted via `#[pure]` until M3; each `#[pure]` is recorded in
  `kontra.lock` as trust.
- FIFO order of `ringbuf` is not expressible without ghost state (`#[ghost]` is later).
- EmbedEvalC (named in the spec as a bug source) could not be found; not cited.
- The Bash guard is a text match: it also blocks harmless commands that merely mention the approve command or
  a protected path next to a write verb (e.g. writing docs through a heredoc). Use the Write tool for docs.
