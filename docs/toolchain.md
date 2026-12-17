# Toolchain (M0, recorded 2026-12-13)

| Tool | Version | Use |
|---|---|---|
| rustc / cargo (stable, pinned in `rust-toolchain.toml`) | 1.100.1 (20ddd0171 2026-11-25) | everything by default |
| clippy | 0.1.100 | build tier |
| rustfmt | 1.11.0-stable | formatting |
| target `riscv32imc-unknown-none-elf` | with 1.100.1 | ESP32-C3, no_std check |
| nightly (pinned) | nightly-2026-12-13 = rustc 1.102.0-nightly (fb83c26bd 2026-12-12) | Miri; `rustc_driver` from M3 |
| Miri | 0.1.0 (fb83c26bd6 2026-12-12) | `--deep` UB checks |
| Kani | 0.68.0, CBMC 6.11.0 (brings its own nightly-2026-08-21) | `--deep` only, from M4 |
| rustup | 1.29.3 | |

Install commands used:

```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable --component clippy,rustfmt
rustup target add riscv32imc-unknown-none-elf
rustup toolchain install nightly-2026-12-13 --profile minimal --component miri,rust-src,rustc-dev,llvm-tools-preview
cargo +nightly-2026-12-13 miri setup
cargo install --locked kani-verifier && cargo kani setup
```

Smoke tests passed: a `#![no_std]` lib builds for riscv32imc; `cargo +nightly-2026-12-13 miri test`
reports an out-of-bounds `get_unchecked`.

Note: running two rustup installs at once (e.g. `cargo kani setup` while a `rust-toolchain.toml`
auto-install runs) fails with a rename error in `~/.rustup/downloads`; rerun one at a time.
