# Kontra

**North star:** optimize coding for low-level development by AI — useful for real low-level work (device
drivers, embedded firmware and similar) — and it must work *provably* (measured or proven, misses reported).
General fixes over patches.

A contract layer for AI-written low-level Rust. Spec: `docs/superpowers/specs/2026-12-13-kontra-design.md`.
Current plan: `docs/superpowers/plans/2026-12-13-kontra-m0-m1.md`. Resume from `PROGRESS.md`.

## The loop
- Run `bin/ck` after every edit (the hooks also run it). Exit: 0 pass, 1 fail/needs_review, 2 unknown, 3 tool error.
- Each failure line is `STATUS tier contract_id file:line:col kind: message (hint: ...)`; full JSON in `target/kontra/report.json`.
- Before editing a function, run `bin/ck context <Type::fn>`: its contracts, its callees' contracts, bug classes.
- Fix code to meet the contract. A contract that is wrong is a question for the user, not an edit to make quietly.

## Rules
- Contracts before code: write and get contracts reviewed first; the human reviews contracts, the machine checks code.
- Contract changes that weaken (removed/changed clause, new `requires`, new `#[pure]`) need a human approval:
  the user types `! bin/ck approve`.
- Never edit `kontra.lock`, `bugs/list/`, `control/` (hooks block it). Never run the approve command yourself.
- No comments addressed to an AI in code. Facts go in contracts (`source = "..."` for document facts).
- Targets live in `targets/` and declare `[features] kontra = ["kontra/enabled"]`.
- Toolchain versions: `docs/toolchain.md`. Spend no money (paid APIs) without asking.
