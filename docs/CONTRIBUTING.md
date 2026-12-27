# Contributing to Bonk

Bonk erases disks: a mistake here costs someone their data. Issues and pull requests are written in English.

Open an issue first for anything beyond a small fix, such as a new feature, a behavior change or a new dependency. Who decides, and how, is on the [governance page](https://docs.bonk-os.app/docs/governance.html). A pull request carries one logical change, and a fix does not carry a refactoring. Code specific to an operating system stays in `bonk-hal`; the transport of an optical drive stays in `bonk-optical`.

Never test on a real disk you care about. Use `bonk write --simulate`, image files or a virtual machine.

A system disk is never offered or written, and a change must not weaken the filter or the identity check made before writing.

A new feature comes with the tests that prove it. A fixed bug keeps a test that failed before the fix. No test depends on the clock, the real network or a real disk. Say what you did not verify, such as a system, a version or a piece of hardware: a simulated run is not a real one.

Error codes, exit codes, JSON schemas and the service protocol are stable contracts: they do not change without a version bump. A new dependency explains its need, the alternatives and its license, which must be compatible with MIT (`cargo deny check`).

## Setup

Install [rustup](https://rustup.rs). It reads `rust-toolchain.toml` and installs the pinned compiler with `rustfmt` and `clippy` at the first `cargo` command. Building needs a C compiler, `build-essential` on Debian and Ubuntu, where `.github/linux-packages.txt` lists the tools the tests call; CI installs the same list.

```bash
git clone https://github.com/FantasmaGlad/Bonk.git
cd Bonk
sudo apt-get install -y build-essential
grep -vE '^[[:space:]]*(#|$)' .github/linux-packages.txt \
  | xargs sudo apt-get install -y --no-install-recommends
cargo install cargo-deny --locked
cargo build --workspace --locked
cargo run -p bonk -- --help
```

## Checks

The checks a pull request must pass:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test -p bonk --no-default-features --locked
cargo deny check
```

The BIOS boot code is edited in `crates/bonk-core/boot/*.s`, then `crates/bonk-core/boot/assemble.sh` regenerates `crates/bonk-core/src/boot/*.bin` and `crates/bonk-core/boot/test-*.bin`, which are committed with it. Only the Rust toolchain is used.

After a change to `crates/bonk/assets/bonk-logo.png`, `python3 crates/bonk/assets/design/icons.py` (which needs Pillow) regenerates the icons, which are committed with it.

Commits follow Conventional Commits, in lower case, with a scope: `fix(parser): reject truncated headers`.

Contributions are accepted under the [MIT license](../LICENSE); a new source file opens with the two SPDX lines of the others ([LICENSING.md](LICENSING.md)). Conduct follows the [code of conduct](CODE_OF_CONDUCT.md). Security issues follow [SECURITY.md](SECURITY.md).
