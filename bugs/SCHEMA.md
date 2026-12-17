# Seeded-bug list schema

`bugs/list/<target>.toml` holds the seeded bugs for one target. Each file is a
list of `[[bug]]` tables. The list is committed before the target's contracts
exist (honesty protocol, design spec section 7.7) and is never edited after
that commit. Patches that inject each bug come later (M5) and live elsewhere.

## Entry

```toml
[[bug]]
id = "rb-001"                 # rb-NNN / sht-NNN, never reused
target = "ringbuf"            # ringbuf | ringbuf-spsc | sht40
class = "wrong_wrap"          # off_by_one | missing_crc_check | early_read | conversion_overflow |
                              # alloc_in_isr | unchecked_index | missing_error_propagation |
                              # wrong_wrap | torn_update | wrong_ordering | other:<name>
summary = "one sentence: what the buggy code does"
source = "URL or full citation"
source_note = "what the source says, in one or two sentences"
predicted_tier = "tests"      # contracts | build | effects | tests | deep | emulation | miss
predicted_why = "which planned contract/check catches it, or why nothing will"
```

All eight keys are required in every entry.

## Fields

- `id`: `rb-NNN` for `ringbuf` and `ringbuf-spsc`, `sht-NNN` for `sht40`.
  Unique across all files. An id is never reused, even if its entry is dropped.
- `target`: the code under test the bug is injected into.
  - `ringbuf`: single-owner `RingBuf<const CAP: usize>` (M1).
  - `ringbuf-spsc`: the `split()` into `Producer`/`Consumer` over atomics (M1b),
    one side in a task and the other in an ISR.
  - `sht40`: the `embedded-hal` 1.0 `I2c` + `DelayNs` driver.
- `class`: one of the fixed classes, or `other:<name>` (snake_case) when none fits.
- `summary`: what the buggy code does in *our* target's public API, adapted
  from the real bug in the source.
- `source`: a URL (GitHub issue, PR, commit, changelog, datasheet, paper) that
  was opened and read when the entry was written. Never an invented URL.
- `source_note`: what the source actually says, so a reader can check the
  adaptation without opening it.
- `predicted_tier`: the first tier expected to catch the bug, given the planned
  design (spec section 7.4, 7.5, 7.5a):
  - `contracts`: static spec checks / contract lock.
  - `build`: `cargo check` + strict clippy + `deny(unsafe_code)` outside allow-listed modules.
  - `effects`: static `no_alloc` / `no_block` / `no_panic` / `isr_safe` call-graph check (M3).
  - `tests`: runtime contract checks, generated property and call-sequence tests,
    the SHT40 simulator with fault injection and virtual time, and the preemption explorer.
  - `deep`: Miri, large property budgets, Kani.
  - `emulation`: ESP32-C3 image under QEMU.
  - `miss`: nothing planned is expected to catch it.
- `predicted_why`: the specific contract or check expected to fire, or why none will.

## Rules

- Predictions are made in the same commit as the list. A mismatch with the
  measured result is reported in `docs/results/`, never fixed by editing the list.
- Misses are recorded as prominently as catches.
