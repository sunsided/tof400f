# Contributing to tof400f

Thank you for your help. This file describes the setup of the repository. It also describes
what a change needs before a merge.

## Setup

1. Install Rust with [rustup](https://rustup.rs/). `Cargo.toml` declares the MSRV
   (`rust-version`). Add the embedded targets:
   `rustup target add thumbv6m-none-eabi thumbv7em-none-eabihf riscv32imc-unknown-none-elf`.
2. Install [Task](https://taskfile.dev/installation/). All commands below use Task. Run
   `task` to list them.
3. Optional tools: if a task needs a tool that is missing, the task tells you.
   - [cargo-nextest](https://nexte.st/) for faster tests;
   - [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and
     [cargo-hack](https://github.com/taiki-e/cargo-hack);
   - [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) for coverage;
   - [typos](https://github.com/crate-ci/typos);
   - [mermaid-cli](https://github.com/mermaid-js/mermaid-cli) if you change diagrams. If
     Chromium cannot start its sandbox, set `MMDC_NO_SANDBOX=1`;
   - [uv](https://docs.astral.sh/uv/) for actionlint and zizmor (`task lint:actions`);
   - nightly Rust plus [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) for fuzz tests;
   - [Kani](https://model-checking.github.io/kani/) for the proofs
     (`cargo install --locked kani-verifier && cargo kani setup`);
   - the `esp` toolchain from [espup](https://github.com/esp-rs/espup) for the Xtensa build.
4. Install the git hooks with [prek](https://prek.j178.dev/) (`prek install`), or with
   `pre-commit install`. Fast checks run on commit. On push, clippy and the tests run.

## Everyday commands

| Command | What it does |
|---|---|
| `task test` | Runs the tests (with nextest, if it is installed) and the doctests |
| `task test:prop` | Runs the property tests with 10000 cases |
| `task lint` | Runs clippy (pedantic), the separator ban, the README link check, typos, the mermaid check and the workflow lints |
| `task fmt` | Formats the code |
| `task doc` | Builds the docs with private items. It treats warnings as errors |
| `task build:embedded` | Builds the `no_std` crates for Cortex-M0+, Cortex-M4F and RISC-V |
| `task kani` | Runs the Kani proof harnesses |
| `task fuzz:smoke` | Runs each fuzz target for a short time (needs nightly) |
| `task ci` | Runs all CI steps. Run it before you open a PR |
| `task clean` | Removes the build output. It keeps fuzz corpora and crash artifacts |

## Code style

- Every item has a doc comment. This includes private items.
- Do not use `mod.rs`. Use `foo.rs` plus `foo/`.
- Do not use `// ----` separator comments. Split the file into modules instead.
- Keep functions small. Extract helpers and give them descriptive names.
- `clippy::pedantic` and the safety-critical restriction lints must pass. If a lint is wrong
  in one place, put `#[expect(lint, reason = "...")]` on that item. The reason states the
  invariant that makes the code safe. Never use `#[allow]`.
- Do not use unsafe code. All crates forbid it.
- Do not use lossy `as` casts. Do not leave overflow to the build profile. Do not index
  without a bound check. On paths that a device or a bus can reach, do not panic. Return
  errors instead.
- `tof400f-commands` and `tof400f-ng` are `no_std` and do not allocate.
- The driver bodies are in `tof400f-ng/src/serial.rs` (UART) and
  `tof400f-ng/src/vl53l1x/driver.rs` (I²C). One macro each generates the blocking and the
  async driver.
- README and doc links use absolute URLs, because crates.io renders READMEs outside GitHub.
  Mermaid diagrams are welcome.
- Write docs and comments in [ASD-STE100 Simplified Technical English](https://www.asd-ste100.org)
  (STE): short sentences, active voice, no -ing forms, one idea per sentence.

The review rules for each area are in
[.github/instructions/](https://github.com/sunsided/tof400f/tree/main/.github/instructions).

## Branches

This repository uses **GitHub Flow**:

- `main` is always ready for a release.
- Do the work on `feature/<topic>` branches. Use feature branches for bug fixes too.
- Open a PR into `main`.

Do not use other prefixes (`fix/`, `chore/`, `deps/`, ...). `task lint:branch`, the pre-push
hook and CI check the branch name. Bot branches (`release/*` from release-plz,
`dependabot/*`) are the only exceptions. Rename Copilot's `copilot/*` branches to
`feature/*` before anyone works on them.

## Commits and pull requests

- Write commit subjects in the **imperative mood**, as Git itself does: "Add parser for pair
  lists", "Fix overflow in tile index". Do not write "Added ...", "Adds ..." or `feat: ...`.
  The first commits of this repository used Conventional Commits; that style is retired.
- Keep the subject to 72 characters or fewer. Start it with a capital letter. Do not end it
  with a period. Then add a blank line and a body that explains *why*. The `commit-msg` hook
  checks the subject.
- The first verb of the subject (Add, Fix, Remove, ...) sets only the version bump. For
  incompatible changes, write a `BREAKING CHANGE:` line in the body.
- A PR merges with a merge commit, or as a squash. A squash uses the PR title and
  description. Write both with care. GitHub deletes the head branch after the merge.
- Keep PRs focused. CI must be green.
- Write a changelog entry under `[Unreleased]` for every user-visible change; mark breaking
  ones `[**breaking**]`. Do not bump versions by hand: release-plz does that. The releases are
  automatic (see below).

## Releases

Versions follow [Semantic Versioning 2.0](https://semver.org/spec/v2.0.0.html), as Cargo
implements it. In `0.x`, a minor bump is a breaking change.

[release-plz](https://release-plz.dev/) does the releases. `tof400f-commands` and
`tof400f-ng` each have their own version. Each merge to `main` updates a release PR. A merge
of that PR tags the changed crates (`vX.Y.Z` for `tof400f-ng`, `tof400f-commands-vX.Y.Z`) and creates the GitHub Releases. Each
tag then starts `publish-crates-io.yml`. This workflow publishes that crate to crates.io
through trusted publishing. It runs in the protected `crates-io` environment.
`tof400f-sim` is never released.

If a publish fails, the tag stays. Fix the cause, then run the failed job again. Do not
delete and recreate the tag.

## License

If you contribute, you agree that your contributions are licensed under
`EUPL-1.2 OR MIT OR Apache-2.0`, the same terms as the project. See the License section of
the README.
