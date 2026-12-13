# Kontra: a contract layer for AI-written low-level Rust — design

Date: 2026-12-13. Status: approved by the user, 2026-12-13. **Revision 2 (2026-12-13, after M1): north star,
model state (§7.10), driver-class scope (§7.11), milestone order — pending user approval.**
("Kontra" is a working name, Claude's call; rename freely.)

## 0. North star (user, 2026-12-13)

Optimize coding for low-level development by AI. Kontra must be useful for real development work such as
graphics drivers and embedded devices, and it must work **provably**: every claim is backed by measurement
(the seeded-bug suite with blind controls) or by proof (bounded model checking), and misses are reported as
prominently as catches. When a check misses a bug, the fix is a general mechanism for the bug class, never a
clause aimed at the known bug.

## 1. Intent

AI writes low-level code that passes tests but is often subtly wrong: memory and
concurrency bugs, wrong hardware semantics, timing violations, missing error paths.
The research (NVIDIA "correct but unsafe" CUDA study, KernelBench critiques, embedded-C
studies) shows the failures hide where tests don't look, and that adversarial
machine checking removes most of them.

Hypothesis: **if the facts low-level code depends on (preconditions, ownership,
execution context, timing, hardware semantics) are written as machine-checkable
contracts, and an AI gets fast, precise feedback from checkers, the AI's low-level code
becomes reliably correct.** Syntax is not the bottleneck; checkable meaning is.

Kontra is a prototype to test that hypothesis. The first user is Claude, working in
Claude Code on this machine: write a driver with contracts, run one command, get a
precise machine-readable verdict, fix, repeat. Later users: Bringup's firmware agent
(ESP32-C3 boards), and an AI-first surface language ("front end C") over the same core.

## 2. Goals

1. A contract vocabulary for low-level Rust: pre/postconditions with `old()`, type
   invariants, ghost (spec-only) state, effects (`no_alloc`, `no_block`, `no_panic`,
   `isr_safe`, ...), timing contracts.
2. A language-independent **core**: contract IR, checker orchestration, diagnostic
   schema. The Rust front end is one producer of IR; a future own-syntax front end is
   another. Nothing in the core may depend on Rust syntax.
3. One command, `ck`, that runs checking tiers fastest-first, stops at the first failing
   tier, and emits a stable JSON report (plus a short human summary).
4. **Modular checking** (lesson from Verus): each function is checked against the
   *contracts* of its callees, never their bodies. Failures point at one function and
   one contract.
5. Host-side simulated peripherals with fault injection and virtual time, so the inner
   loop needs no hardware and no flashing.
6. A free, objective measure of usefulness: a seeded-bug suite recording which bugs are
   caught, by which tier, and how fast.

## 3. Non-goals (for this prototype)

- Full functional verification of everything. Contracts are as strong as useful.
- The own-syntax front end (C). Designed for, not built.
- Bringup integration. Designed for (JSON report, CLI), not built.
- A paid, automated agent harness that measures AI with/without contracts. Later, and
  only after the free seeded-bug suite shows value (user's spending rule).
- Running on real hardware other than ESP32-C3 (RISC-V) in the hardware tiers. (Revision 2: driver-class
  *code* — registers, DMA, command rings, memory ordering — is in scope on the host via simulated devices,
  §7.11; real GPUs and PCIe hardware are not.)

## 4. Anti-goals (failure even if it "works")

- **Silent false negatives.** If a checker cannot decide something (FFI, `dyn` calls,
  inline asm, unknown external crate), it must say "unknown" and require an explicit,
  greppable trust annotation. "Passed" must mean checked.
- **A slow inner loop.** If tiers 1–3 take more than ~10 s incrementally on this
  machine, Claude will stop running them. Speed is a feature. The budget covers tiers
  1–3 with the default (small) case budget and change-based selection; Miri and big
  budgets live in `--deep`.
- **Prose-only diagnostics.** Every failure must carry: tier, contract id, function,
  file:line span, kind, counterexample/inputs when available, and a one-line hint.
- **Copying an existing tool's model wholesale** (Verus, Prusti, Creusot, Kani
  contracts, `contracts` crate). Use them as backends or lessons; the vocabulary is ours.
- **Annotation burden that dwarfs the code.** If a 100-line driver needs 300 lines of
  contracts, the design is wrong; record it as a finding.

## 5. Constraints

- Develop and run on this machine (Linux, 16 cores, 30 GB RAM with ~9 GB typically
  free, 74 GB disk free). No Rust toolchain installed yet. Heavy solvers must be opt-in.
- No paid API spending. The loop is Claude Code in-session.
- ESP32-C3 is the eventual hardware target (Bringup's chip): `riscv32imc`, `no_std`,
  `esp-hal`, Espressif QEMU fork for emulation.
- Separate repo (`~/Projects/kontra`). Read from Bringup (`~/Documents/3alet-hackathon/
  agent-mesh`, catalog in `catalog/parts.json`), never write to it.

## 6. Approaches considered

- **A. Contract layer over plain Rust + `ck` (chosen).** Our own attributes, lowered to
  several checking backends; plain Rust stays plain Rust, which Claude writes fluently.
  Cost: we write macros and an effects analyzer.
- **B. Build on Verus.** Strongest guarantees, but a foreign dialect, slow and
  memory-hungry SMT, no effects/hardware model, and it would bias the design. Taken as
  lessons only: modular verification, `old()`, ghost state that erases at compile time.
  May become an optional backend later.
- **C. Own AI-first language compiling to Rust.** Fast to prototype with Claude, but
  without A as a baseline we cannot tell whether a gain comes from the language or the
  checks, and Claude's Rust habits would leak into it. Chosen as the *next* front end:
  A's findings (repeated annotations, things macros can't enforce, escape hatches)
  become C's requirements. Shared core makes C a second front end, not a rewrite.

Decision (user, 2026-12-13): **A first, with a core shared with a future C.**

## 7. Design

### 7.1 Repository layout (proposed)

```
kontra/
  core/            # language-independent: contract IR (serde), diagnostics schema,
                   # tier orchestration, report rendering
  rust/
    kontra-spec/   # parser for the contract expression language (shared by macro + extractor)
    kontra-macros/ # #[contract], #[effects], #[invariant], #[ghost], #[timing]
    kontra-extract/# source -> contract IR (uses kontra-spec)
    kontra-effects/# static effects checker
    kontra-rt/     # runtime support: old() snapshots, virtual time, alloc guard
  sim/             # simulated peripherals (embedded-hal traits) with fault injection
  ck/              # the CLI
  targets/         # code under test: ringbuf, sht40 driver, later esp32c3 firmware
  bugs/            # seeded-bug suite: patches + expected detection
  docs/
```

### 7.2 Contract vocabulary (initial)

```rust
#[contract(
    requires = data.len() <= self.free(),
    ensures  = self.len() == old(self.len()) + data.len(),
    ensures  = ret.is_ok(),
)]
#[effects(no_alloc, no_block, no_panic, isr_safe)]
fn push_slice(&mut self, data: &[u8]) -> Result<(), Full>;

#[invariant(self.head < CAP && self.tail < CAP)]
struct RingBuf<const CAP: usize> { ... }

#[timing(min_between(measure_cmd, read_result) = 8_300.us)]   // SHT40 high-repeatability
```

- Expressions are a pure, side-effect-free subset of Rust plus `old(e)`, `ret`,
  `forall`/`exists` over bounded ranges, `implies` (`->`), and ghost fields.
- Effects are a fixed, small lattice to start; transitive by call graph. Definitions
  (Claude's call, revisit after M5):
  - `no_alloc`: no heap allocation, transitively.
  - `no_block`: never waits on anything external or on time: no locks, no spin-until,
    no `DelayNs`, no bus transactions (an I2C transfer counts as blocking). A driver
    like `sht40` is therefore *not* `no_block`; that is a correct answer, not a defect.
  - `no_panic`: no reachable panic in the `kontra` build profile, which has overflow
    checks on: includes arithmetic overflow, out-of-bounds indexing, `unwrap`/`expect`,
    explicit `panic!`.
  - `isr_safe`: `no_alloc` + `no_block` + `no_panic`, plus no non-reentrant locks;
    atomics and `critical_section` are allowed.
- **Code we don't own** (Claude's call): Kontra ships a small spec library with
  contracts and effects for the external items targets actually use (`embedded-hal`
  1.0 traits, the used subset of `core`). Effects can be declared on trait methods
  (trait-level effect bounds, part of our vocabulary), and generic code is checked
  against those bounds; concrete impls (simulators, HALs) are checked to honor them.
  Anything outside the spec library is `unknown`.
- Timing contracts are checked in simulation against virtual time.
- Every contract gets a stable id (`fn path + index`, overridable with `id = "..."`)
  so diagnostics and the bug suite can refer to it.

### 7.3 The core

- **The IR is the single source of truth** (follows from the shared-core decision):
  front ends only parse into IR; runtime checks, property tests, Kani harnesses and
  diagnostics are all generated from IR. The macro may call the same IR→Rust lowering
  at expansion time, but never lowers from syntax directly. Front end C compiles to
  Rust via the same lowering, so the IR may use Rust's scalar/slice/array type
  vocabulary.
- **Contract IR**: JSON-serializable description of functions, their contracts,
  effects, timing constraints, types with invariants, and ghost state. Expressions in a
  small typed AST, not source text.
- **Diagnostic schema** (stable, versioned):
  `{tier, status: fail|unknown|pass, contract_id, function, span{file,line,col},
  kind, message, counterexample?, trace?, hint}`.
- **Orchestration**: tiers declared with cost and dependencies; `ck` runs them in order,
  fail-fast by default, `--all` to continue, `--deep` to include expensive tiers.

### 7.4 Checking tiers

1. **Build + lints**: `cargo check`, clippy with a strict profile, `deny(unsafe_code)`
   outside allow-listed modules.
2. **Effects**: static, whole-crate call-graph check that functions marked
   `no_alloc`/`no_block`/`no_panic`/`isr_safe` only (transitively) call functions with
   compatible effects. Unresolvable calls → `unknown`, require `#[effects(trust = "why")]`.
   Accuracy matters more than ease: builder should prefer MIR-level analysis (pinned
   nightly `rustc_driver`, as Kani/Prusti do) over a `syn`-only approximation; if a
   cheaper approach is used first, its blind spots must surface as `unknown`.
3. **Contract tests**: the macro lowers contracts to runtime checks (in a `kontra`
   cfg/feature; zero cost otherwise). `ck` generates property tests from `requires`
   (inputs drawn to satisfy preconditions, plus boundary values) and runs them against
   simulated peripherals with fault injection. Shrunk counterexamples go in the report.
   Generation is **stateful** (Claude's call): random call *sequences* over a type's
   public methods, each call's `requires` checked against current state, invariants
   checked between calls; wraparound/early-read bugs only appear across sequences.
   Inputs satisfying `requires` start with rejection sampling plus boundary values;
   the rejection rate is reported so weak generation is visible, not silent.
   Fixed small case budget in the default run; bigger budgets under `--deep`.
4. **Deep (opt-in, `--deep`)**: Miri on host tests (UB), large property-test budgets, and Kani bounded model checking, lowering our contracts to
   Kani contracts and using contract-based stubbing for callees (modular checking).
   Memory-capped so it cannot starve the machine.
5. **Emulation (later milestone)**: build the ESP32-C3 image, run under Espressif QEMU,
   contract checks report over a semihosting/UART channel in the same schema.

### 7.5 Simulated peripherals

- Behavioral models implementing `embedded-hal` 1.0 traits (`I2c`, `DelayNs`, later
  `SpiDevice`, digital pins), driven by a **virtual clock**.
- First model: **SHT40** (in Bringup's catalog): command set, CRC-8 on every word,
  measurement duration per repeatability mode, NACK if read too early, soft reset,
  serial number. Fault injection: NACKs, bit flips (bad CRC), stuck bus, clock stretch.
- Models are themselves checked against the datasheet facts they encode (unit tests).

### 7.5a Preemption explorer (user decision, 2026-12-13: in scope)

ISR/task interleaving bugs (torn head/tail updates, wrong atomic ordering, invariants
briefly false when an interrupt lands) are a core low-level bug class and must be
caught on the host.

- Code shared between contexts marks **preemption points**: every atomic access and
  every access to `#[shared]` state is a point where a simulated ISR may run. The
  instrumentation is generated (kontra cfg), not hand-written.
- The explorer runs a task-side call sequence and an ISR-side call sequence and
  enumerates where the ISR fires (exhaustive for small sequences, bounded/randomized
  with a seed beyond that; preemption bound configurable).
- Weak-memory effects: start with sequentially consistent interleavings plus a check
  that orderings used are at least what the contract declares; evaluate `loom` as a
  backend for real weak-memory exploration rather than reimplementing it.
- **Invariant rule:** type invariants must hold at every preemption point visible to
  the other context, unless the region is declared `#[critical]` (interrupts masked),
  in which case they must hold at its exit.
- Every failure reports the exact schedule (seed + list of preemption points) and
  `ck replay <id>` reproduces it deterministically.
- Runs in tier 3 with a small bound by default; larger bounds under `--deep`.

### 7.6 Targets (code under test, in order)

1. `ringbuf`: SPSC ring buffer shared between an ISR and a task — exercises invariants,
   `old()`, effects (`isr_safe`, `no_alloc`), wraparound arithmetic.
2. `sht40`: `no_std` driver over `embedded-hal` — exercises timing contracts, CRC/error
   paths, conversion arithmetic, fault handling.
3. Later: an ESP32-C3 peripheral at register level with typed register semantics
   (read-only, write-1-to-clear, reserved bits), generated from the ESP32-C3 SVD
   (building on the existing PAC rather than replacing it).

### 7.7 Seeded-bug suite (the free measure)

- Each bug is a small patch against a target plus metadata: class (off-by-one, missing
  CRC check, early read, overflow in conversion, alloc in ISR, unchecked index, missing
  error propagation, wrong wrap), and which tier is expected to catch it.
- `ck bugs` applies each patch in a temp worktree, runs `ck`, records caught/missed,
  catching tier, and wall time. Output is a table committed to `docs/results/`.
- **Honesty protocol** (user decision, 2026-12-13):
  1. The bug list is written and committed *before* the target's contracts exist,
     sourced from outside Claude's imagination: the cited studies (EmbedEvalC, CHERI
     prompt suite, NVIDIA "correct but unsafe", MISRA study) and real bug histories of
     comparable drivers/ring buffers (e.g. embedded-hal driver crates' issue trackers,
     heapless/bbqueue fixes). Each entry cites its source. The commit hash is recorded
     in the results.
  2. Expected catching tier is predicted in that same commit; mismatches are reported,
     not edited away.
  3. Control: a separate agent that never sees the contracts or the bug list writes
     plain tests from the datasheet and the public API only. The control run uses those
     tests plus tiers 1–2 (lints, effects) and Miri; only contracts and contract-driven
     generation are removed. The difference is what contracts add.
  4. Results record misses as prominently as catches.

### 7.8 Loop ergonomics for Claude

- `ck` default output: one line per failure, then the JSON path. `ck --json` prints
  JSON only. Exit codes: 0 pass, 1 fail, 2 unknown, 3 tool error.
- A `CLAUDE.md` in the repo telling a session to run `ck` after every edit and how to
  read diagnostics.

### 7.9 Context, debugging and keeping the AI on track (user decision, 2026-12-13)

**No free-text AI instructions in code.** Comments addressed to an AI are unchecked,
rot silently, and are indistinguishable from prompt injection. Facts go in code as
contracts; guidance comes from the checker at the moment it is relevant (diagnostic
`hint`, `next_step`).

- **`ck context <fn>`**: prints a compact slice for one function: its contracts, its
  callees' contracts (not bodies, as in modular checking), linked datasheet facts, and
  bug classes seen in similar code. This is what an AI session should load before
  editing a function, instead of reading whole files.
- **Sources on facts**: `#[source("SHT40 datasheet §4.5, Table 4")]` on contracts and on
  simulator constants, so every number traces back to a document. `ck context` shows them.
- **Debugging**: every failure carries a minimal counterexample and a step trace of
  state (including ghost values); `ck replay <id>` reproduces it; `ck explain <id>`
  walks the trace step by step.
- **Contract-weakening guard**: `ck` compares contracts against the last approved
  baseline (`kontra.lock`, committed). Any weaker `requires`/`ensures`/invariant/effect,
  removed contract, or new trust annotation is reported as `needs_review` and fails
  the run until a human approves it (`ck approve`, which updates the lock). "Weaker"
  is syntactic in v0 (removed/changed clauses count), semantic later.
- **Harness enforcement over memory** (Claude Code hooks, committed in `.claude/`):
  run `ck` after every edit; block ending a task while `ck` fails; protect the
  committed bug list, blind control tests and `kontra.lock` from edits by the agent.
- **Contracts before code**: for each target the contracts are written and reviewed
  first; the human reviews contracts (short), the machine checks code (long).
- **`PROGRESS.md`**: milestone status and the next step, updated at each milestone, so
  a new session resumes from the repo rather than chat history. `CLAUDE.md` stays
  short and points at `PROGRESS.md`, `ck` and `ck context`.

### 7.10 Model state (Revision 2; the general fix for content bugs)

M1 finding: a seeded wraparound bug in `ringbuf` was missed by the contracts, which pinned only the length and
the front byte. Any collection-like type (ring buffers, queues, descriptor rings, command rings) has the same
gap. The general mechanism is an abstract **model** that exists only for checking:

- `#[model] fn model(&self) -> M` on a type: spec-only, compiled only with feature `kontra` (it may use `std`,
  e.g. `Vec<u8>`), erased otherwise. It is the type's meaning; contracts are written over it.
- Expression language gains sequence operations over models: concatenation (`++`), slicing (`s[a..b]`),
  `len`, element access, sequence literals (`[b]`), and equality. `old(self.model())` snapshots the whole model.
- Example: `push` ensures `ret.is_ok() -> self.model() == old(self.model()) ++ [b]`; `pop` ensures
  `ret == old(self.model()).first() && self.model() == old(self.model())[1..]`.
- Model functions are trusted spec code: listed in `kontra.lock`, changes need human approval.
- The same models feed Kani harnesses (M4) and the preemption explorer (M1b), which become stronger when
  contracts describe contents.
- Acceptance test: the M1 seeded wrap bug (`% CAP` dropped in `push`) is caught with no clause written for it,
  and `ringbuf`'s contracts become shorter, not longer.

### 7.11 Driver-class scope (Revision 2)

To serve graphics drivers and similar work, Kontra must handle these on the host, with simulated devices:

- **Registers (MMIO):** typed register semantics (read-only, write-1-to-clear, reserved bits, read side
  effects), access width, and contracts on register sequences (e.g. "enable only after reset completes").
- **DMA and shared memory:** buffers the device reads/writes; ownership hand-off (CPU vs device), cache
  maintenance and barriers as contract-visible events; "CPU must not touch a buffer the device owns".
- **Command / descriptor rings:** producer-consumer rings shared with a device (head/tail registers,
  doorbells, wrap, fences). Model state (§7.10) describes their contents.
- **Memory ordering:** required orderings declared in contracts and checked (preemption explorer, `loom`
  evaluation as in §7.5a), extended to CPU↔device ordering.
- **Error paths:** timeouts, device hang and reset, partial completion; fault injection in device models.

Driver-class target (after M2): a simulated device with registers, a descriptor ring, DMA buffers and
interrupts, plus a driver for it, modelled on public, documented designs (e.g. virtio-style queues), with
its own sourced seeded-bug list written before its contracts (honesty protocol). This is how "useful for
graphics drivers" is measured rather than asserted. A real GPU driver is out of scope for the prototype.

## 8. Milestones

- **M0** Toolchain: rustup (stable + one pinned nightly), riscv32imc target, clippy,
  Miri, proptest; Kani installed but only used by `--deep`. Record versions.
- **M1** `CLAUDE.md`, `PROGRESS.md`, hooks; core IR + diagnostics schema, `kontra.lock`
  + weakening guard, `ck context`, `kontra-spec` parser, `#[contract]`/`#[invariant]`
  lowered to runtime checks, `ck` tiers 1+3 on `ringbuf`.
- **M1b** Preemption explorer on `ringbuf` (task/ISR interleavings, replay).
- **M2** SHT40 simulator with virtual time and faults; `sht40` driver with contracts and
  `#[timing]`; property-test generation from `requires`.
- **M3** Effects checker (tier 2), with `unknown` + trust annotations.
- **M4** Deep tier via Kani with contract-based stubbing.
- **M0b** (before M1 contracts are written) bug list for `ringbuf` and `sht40`, sourced
  and committed per the honesty protocol.
- **M5** Seeded-bug suite + blind control tests + control run; write up findings, including annotation burden
  and what macros couldn't express (input to front end C).
- **M6** QEMU ESP32-C3 tier and typed registers.

Revision 2 order (user, 2026-12-13): M0, M0b, M1 done → **M1c model state (§7.10)** → M1b preemption explorer →
M2 → M3 → M4 (moved earlier in priority: proof is part of the north star) → **M4b driver-class target
(§7.11)** with its own bug list → M5 seeded-bug suite over all targets → M6.

Success for the prototype: after M5, the seeded-bug table shows contracts catching bugs
plain tests miss, **including on the driver-class target**, with tiers 1–3 under ~10 s incremental; Kani
proves the core contracts of at least `ringbuf` and the driver's ring within stated bounds; and a written
list of requirements for front end C.

## 9. Left to the builder

- Exact crate boundaries and names inside the layout above.
- Contract expression grammar details beyond §7.2, as long as it stays pure and maps to
  the IR.
- Property-testing library (proptest vs. own generator), clippy profile contents.
- How runtime checks are gated (feature vs. cfg).
- Effects checker implementation strategy, within the accuracy rule in §7.4.
